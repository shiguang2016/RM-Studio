use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub const RGSSAD_MAGIC: &[u8; 7] = b"RGSSAD\0";
const MAX_NAME_LEN: u64 = 4096;
const MAX_ENTRIES: usize = 1_000_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveVersion {
    V1,
    V2,
    V3,
}

impl ArchiveVersion {
    pub fn number(self) -> u8 {
        match self {
            Self::V1 => 1,
            Self::V2 => 2,
            Self::V3 => 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArchiveEntry {
    pub name: String,
    pub offset: u64,
    pub size: u64,
    pub data_key: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RgssArchive {
    pub version: ArchiveVersion,
    pub entries: Vec<ArchiveEntry>,
}

pub fn detect_version(path: &Path) -> Result<ArchiveVersion, AppError> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 8];
    file.read_exact(&mut header).map_err(|error| {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            AppError::truncated("archive is shorter than the RGSSAD header")
        } else {
            AppError::io(error)
        }
    })?;
    if &header[..7] != RGSSAD_MAGIC {
        return Err(AppError::new(
            "archive_format_error",
            "RGSSAD magic header is invalid",
        ));
    }
    match header[7] {
        1 => Ok(ArchiveVersion::V1),
        2 => Ok(ArchiveVersion::V2),
        3 => Ok(ArchiveVersion::V3),
        version => Err(AppError::new(
            "archive_format_error",
            format!("unsupported RGSS archive version {version}"),
        )),
    }
}

pub fn parse_archive(path: &Path) -> Result<RgssArchive, AppError> {
    parse_archive_with_cancel(path, || false)
}

pub fn parse_archive_with_cancel(
    path: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<RgssArchive, AppError> {
    let file = File::open(path)?;
    let file_len = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut header = [0u8; 8];
    read_exact(&mut reader, &mut header)?;
    if &header[..7] != RGSSAD_MAGIC {
        return Err(AppError::archive("RGSSAD magic header is invalid"));
    }
    match header[7] {
        1 => parse_v1(&mut reader, file_len, ArchiveVersion::V1, &is_cancelled),
        2 => parse_v1(&mut reader, file_len, ArchiveVersion::V2, &is_cancelled),
        3 => parse_v3(&mut reader, file_len, ArchiveVersion::V3, &is_cancelled),
        version => Err(AppError::archive(format!(
            "unsupported RGSS archive version {version}"
        ))),
    }
}

fn parse_v1<R: Read + Seek>(
    reader: &mut BufReader<R>,
    file_len: u64,
    version: ArchiveVersion,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<RgssArchive, AppError> {
    let mut key = 0xdead_cafeu32;
    let mut pos = 8u64;
    let mut entries = Vec::new();
    while pos < file_len {
        if is_cancelled() {
            return Err(AppError::new("cancelled", "archive indexing was cancelled"));
        }
        if entries.len() >= MAX_ENTRIES {
            return Err(AppError::archive(
                "archive entry count exceeds the safety limit",
            ));
        }
        let name_len = read_v1_u32(reader, &mut key)? as u64;
        pos = pos
            .checked_add(4)
            .ok_or_else(|| AppError::archive("offset overflow"))?;
        validate_name_len(name_len, pos, file_len)?;
        let mut name_bytes = vec![0u8; name_len as usize];
        read_exact(reader, &mut name_bytes)?;
        for byte in &mut name_bytes {
            *byte ^= (key & 0xff) as u8;
            key = key.wrapping_mul(7).wrapping_add(3);
        }
        pos = pos
            .checked_add(name_len)
            .ok_or_else(|| AppError::archive("offset overflow"))?;
        let size = read_v1_u32(reader, &mut key)? as u64;
        pos = pos
            .checked_add(4)
            .ok_or_else(|| AppError::archive("offset overflow"))?;
        let end = pos
            .checked_add(size)
            .ok_or_else(|| AppError::archive("entry size overflow"))?;
        if end > file_len {
            return Err(AppError::archive("archive entry extends beyond the file"));
        }
        entries.push(ArchiveEntry {
            name: normalize_name(&name_bytes),
            offset: pos,
            size,
            data_key: key,
        });
        reader.seek(SeekFrom::Start(end))?;
        pos = end;
    }
    if pos != file_len {
        return Err(AppError::archive(
            "archive ends at an invalid entry boundary",
        ));
    }
    Ok(RgssArchive { version, entries })
}

fn parse_v3<R: Read + Seek>(
    reader: &mut BufReader<R>,
    file_len: u64,
    version: ArchiveVersion,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<RgssArchive, AppError> {
    let seed = read_u32(reader)?;
    let struct_key = seed.wrapping_mul(9).wrapping_add(3);
    let mut pos = 12u64;
    let mut entries = Vec::new();
    let mut terminated = false;
    while pos < file_len {
        if is_cancelled() {
            return Err(AppError::new("cancelled", "archive indexing was cancelled"));
        }
        if entries.len() >= MAX_ENTRIES {
            return Err(AppError::archive(
                "archive entry count exceeds the safety limit",
            ));
        }
        let offset = (read_u32(reader)? ^ struct_key) as u64;
        let size = (read_u32(reader)? ^ struct_key) as u64;
        let data_key = read_u32(reader)? ^ struct_key;
        let name_len = (read_u32(reader)? ^ struct_key) as u64;
        pos = pos
            .checked_add(16)
            .ok_or_else(|| AppError::archive("offset overflow"))?;
        if offset == 0 {
            terminated = true;
            break;
        }
        validate_name_len(name_len, pos, file_len)?;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| AppError::archive("entry size overflow"))?;
        if end > file_len {
            return Err(AppError::archive("archive entry extends beyond the file"));
        }
        let mut name_bytes = vec![0u8; name_len as usize];
        read_exact(reader, &mut name_bytes)?;
        for (index, byte) in name_bytes.iter_mut().enumerate() {
            let shift = (index % 4) * 8;
            *byte ^= ((struct_key >> shift) & 0xff) as u8;
        }
        pos = pos
            .checked_add(name_len)
            .ok_or_else(|| AppError::archive("offset overflow"))?;
        if pos > file_len {
            return Err(AppError::archive(
                "archive entry name extends beyond the file",
            ));
        }
        entries.push(ArchiveEntry {
            name: normalize_name(&name_bytes),
            offset,
            size,
            data_key,
        });
    }
    if !terminated {
        return Err(AppError::archive(
            "archive has no valid offset-zero terminator",
        ));
    }
    Ok(RgssArchive { version, entries })
}

fn read_v1_u32<R: Read>(reader: &mut R, key: &mut u32) -> Result<u32, AppError> {
    let mut bytes = [0u8; 4];
    read_exact(reader, &mut bytes)?;
    let value = u32::from_le_bytes(bytes) ^ *key;
    *key = key.wrapping_mul(7).wrapping_add(3);
    Ok(value)
}

fn read_u32<R: Read>(reader: &mut R) -> Result<u32, AppError> {
    let mut bytes = [0u8; 4];
    read_exact(reader, &mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_exact<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<(), AppError> {
    reader.read_exact(buffer).map_err(|error| {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            AppError::truncated("archive ended in the middle of an entry")
        } else {
            AppError::io(error)
        }
    })
}

fn validate_name_len(name_len: u64, pos: u64, file_len: u64) -> Result<(), AppError> {
    if name_len > MAX_NAME_LEN {
        return Err(AppError::archive("archive entry name exceeds 4096 bytes"));
    }
    if pos
        .checked_add(name_len)
        .map_or(true, |end| end + 4 > file_len)
    {
        return Err(AppError::archive("archive entry header is truncated"));
    }
    Ok(())
}

fn normalize_name(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_v1(entries: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
        let mut key = 0xdead_cafeu32;
        let mut bytes = b"RGSSAD\0\x01".to_vec();
        for (name, content) in entries {
            bytes.extend(((*name).len() as u32 ^ key).to_le_bytes());
            key = key.wrapping_mul(7).wrapping_add(3);
            for byte in name.as_bytes() {
                bytes.push(*byte ^ (key & 0xff) as u8);
                key = key.wrapping_mul(7).wrapping_add(3);
            }
            bytes.extend((content.len() as u32 ^ key).to_le_bytes());
            key = key.wrapping_mul(7).wrapping_add(3);
            bytes.extend(crate::core::rgss::decrypt::decrypt_data(content, key));
        }
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(&bytes).unwrap();
        file
    }

    fn write_v3(entries: &[(&str, &[u8], u32)]) -> tempfile::NamedTempFile {
        let seed = 0x1234_5678u32;
        let struct_key = seed.wrapping_mul(9).wrapping_add(3);
        let mut bytes = b"RGSSAD\0\x03".to_vec();
        bytes.extend(seed.to_le_bytes());
        let data_offset = 12
            + entries.len() * 16
            + entries.iter().map(|(name, _, _)| name.len()).sum::<usize>()
            + 16;
        let mut offset = data_offset as u32;
        let mut data = Vec::new();
        for (name, content, key) in entries {
            for value in [
                offset ^ struct_key,
                content.len() as u32 ^ struct_key,
                *key ^ struct_key,
                name.len() as u32 ^ struct_key,
            ] {
                bytes.extend(value.to_le_bytes());
            }
            bytes.extend(
                name.bytes()
                    .enumerate()
                    .map(|(index, byte)| byte ^ struct_key.to_le_bytes()[index % 4]),
            );
            data.extend(crate::core::rgss::decrypt::decrypt_data(content, *key));
            offset += content.len() as u32;
        }
        for value in [struct_key, struct_key, struct_key, struct_key] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(data);
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(&bytes).unwrap();
        file
    }

    #[test]
    fn parses_v1_and_v3_fields_and_keys() {
        let v1 = write_v1(&[
            ("Data\\Actor.rxdata", b"hello"),
            ("Graphics/a.png", &[1, 2, 3]),
        ]);
        let parsed = parse_archive(v1.path()).unwrap();
        assert_eq!(parsed.version, ArchiveVersion::V1);
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].name, "Data/Actor.rxdata");
        assert_ne!(parsed.entries[0].data_key, parsed.entries[1].data_key);

        let v3 = write_v3(&[("Data/Actor.rvdata2", b"world", 0x0102_0304)]);
        let parsed = parse_archive(v3.path()).unwrap();
        assert_eq!(parsed.version, ArchiveVersion::V3);
        assert_eq!(parsed.entries[0].data_key, 0x0102_0304);
        assert_eq!(parsed.entries[0].size, 5);
    }

    #[test]
    fn rejects_bad_headers_truncation_and_unbounded_names() {
        let mut bad = tempfile::NamedTempFile::new().unwrap();
        bad.write_all(b"NOTARCH\0\x01").unwrap();
        assert!(detect_version(bad.path()).is_err());

        let mut v3 = write_v3(&[("a", b"x", 7)]);
        let file = v3.as_file_mut();
        file.set_len(14).unwrap();
        assert!(parse_archive(v3.path()).is_err());

        let mut short = tempfile::NamedTempFile::new().unwrap();
        short.write_all(b"RGSSAD\0\x01\xff\xff\xff\xff").unwrap();
        assert!(parse_archive(short.path()).is_err());
    }
}
