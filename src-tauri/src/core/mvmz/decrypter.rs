use super::super::model::MvmzHeaderConfig;
use crate::error::AppError;

pub const PNG_MAGIC_16: [u8; 16] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
];

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, AppError> {
    if hex.len() % 2 != 0 || !hex.bytes().all(|byte| hex_nibble(byte).is_some()) {
        return Err(AppError::new(
            "invalid_header",
            "hex input must contain an even number of hexadecimal characters",
        ));
    }
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| Ok((hex_nibble(pair[0]).unwrap() << 4) | hex_nibble(pair[1]).unwrap()))
        .collect()
}

pub fn validate_key(key: &str, header_len: usize) -> Result<Vec<u8>, AppError> {
    if key.len() != header_len * 2 || !key.bytes().all(|byte| hex_nibble(byte).is_some()) {
        return Err(AppError::new(
            "invalid_key",
            format!(
                "key must contain exactly {} hexadecimal characters",
                header_len * 2
            ),
        ));
    }
    hex_to_bytes(key).map_err(|_| AppError::new("invalid_key", "key is not valid hexadecimal"))
}

pub fn build_fake_header(header: &MvmzHeaderConfig) -> Result<Vec<u8>, AppError> {
    if header.header_len == 0 {
        return Err(AppError::new(
            "invalid_header",
            "header_len must be positive",
        ));
    }
    let mut bytes = Vec::new();
    for value in [&header.signature, &header.version, &header.remain] {
        bytes.extend(hex_to_bytes(value)?);
    }
    if bytes.len() != header.header_len {
        return Err(AppError::new(
            "invalid_header",
            format!(
                "header components contain {} bytes, expected {}",
                bytes.len(),
                header.header_len
            ),
        ));
    }
    Ok(bytes)
}

#[derive(Debug, Clone)]
pub struct MvmzDecrypter {
    key_bytes: Option<Vec<u8>>,
    pub header: MvmzHeaderConfig,
}

impl MvmzDecrypter {
    pub fn new(key: Option<&str>, header: MvmzHeaderConfig) -> Result<Self, AppError> {
        build_fake_header(&header)?;
        let key_bytes = match key {
            Some(value) if !value.is_empty() => Some(validate_key(value, header.header_len)?),
            _ => None,
        };
        Ok(Self { key_bytes, header })
    }

    pub fn has_key(&self) -> bool {
        self.key_bytes.is_some()
    }

    pub fn verify_fake_header(&self, data: &[u8]) -> Result<bool, AppError> {
        let fake = build_fake_header(&self.header)?;
        Ok(data.len() >= fake.len() && data[..fake.len()] == fake)
    }

    pub fn decrypt(&self, data: &[u8], verify_header: bool) -> Result<Vec<u8>, AppError> {
        if data.len() < self.header.header_len * 2 {
            return Err(AppError::truncated(
                "encrypted MV/MZ file is shorter than its header and XOR region",
            ));
        }
        if verify_header && !self.verify_fake_header(data)? {
            return Err(AppError::new(
                "header_mismatch",
                "encrypted resource header does not match the configured signature/version/remain",
            ));
        }
        self.xor_bytes(&data[self.header.header_len..])
    }

    pub fn encrypt(&self, data: &[u8]) -> Result<Vec<u8>, AppError> {
        if data.len() < self.header.header_len {
            return Err(AppError::truncated(
                "plain resource is shorter than the configured XOR region",
            ));
        }
        let encrypted = self.xor_bytes(data)?;
        let fake = build_fake_header(&self.header)?;
        let mut output = Vec::with_capacity(fake.len() + encrypted.len());
        output.extend(fake);
        output.extend(encrypted);
        Ok(output)
    }

    pub fn restore_png_header(data: &[u8], header: &MvmzHeaderConfig) -> Result<Vec<u8>, AppError> {
        validate_png_layout(data, header)?;
        let mut output = Vec::with_capacity(data.len() - header.header_len);
        output.extend(PNG_MAGIC_16);
        output.extend(&data[header.header_len * 2..]);
        Ok(output)
    }

    pub fn key_from_png(data: &[u8], header: &MvmzHeaderConfig) -> Result<String, AppError> {
        validate_png_layout(data, header)?;
        let mut output = String::with_capacity(32);
        for index in 0..16 {
            output.push_str(&format!(
                "{:02x}",
                PNG_MAGIC_16[index] ^ data[header.header_len + index]
            ));
        }
        Ok(output)
    }

    /// Decrypt a body chunk after the fake header has already been consumed.
    /// `body_offset` is the chunk's absolute position in the decrypted body.
    pub fn decrypt_body_chunk(&self, data: &mut [u8], body_offset: u64) -> Result<(), AppError> {
        let key = self
            .key_bytes
            .as_ref()
            .ok_or_else(|| AppError::new("missing_key", "an encryption key is required"))?;
        for (index, byte) in data.iter_mut().enumerate() {
            let position = body_offset
                .checked_add(index as u64)
                .ok_or_else(|| AppError::new("internal_error", "decrypted body offset overflow"))?;
            if position < self.header.header_len as u64 {
                *byte ^= key[position as usize];
            }
        }
        Ok(())
    }

    fn xor_bytes(&self, data: &[u8]) -> Result<Vec<u8>, AppError> {
        let key = self
            .key_bytes
            .as_ref()
            .ok_or_else(|| AppError::new("missing_key", "an encryption key is required"))?;
        let mut output = data.to_vec();
        for (index, byte) in output.iter_mut().take(self.header.header_len).enumerate() {
            *byte ^= key[index];
        }
        Ok(output)
    }
}

fn validate_png_layout(data: &[u8], header: &MvmzHeaderConfig) -> Result<(), AppError> {
    if header.header_len != PNG_MAGIC_16.len() {
        return Err(AppError::new(
            "invalid_header",
            "PNG recovery requires a 16-byte MV/MZ header",
        ));
    }
    let fake = build_fake_header(header)?;
    if data.len() < header.header_len * 2 {
        return Err(AppError::truncated(
            "encrypted PNG is shorter than 32 bytes",
        ));
    }
    if data[..fake.len()] != fake {
        return Err(AppError::new(
            "header_mismatch",
            "PNG header does not match the configured MV/MZ header",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn make_png(body_len: usize) -> Vec<u8> {
        let mut png = Vec::with_capacity(16 + body_len);
        png.extend(PNG_MAGIC_16);
        png.extend((0..body_len).map(|index| (index & 0xff) as u8));
        png
    }

    fn manual_encrypt(plain: &[u8], key_hex: &str, header: &MvmzHeaderConfig) -> Vec<u8> {
        let key = hex_to_bytes(key_hex).unwrap();
        let mut output = build_fake_header(header).unwrap();
        output.extend(plain);
        for index in 0..header.header_len {
            output[header.header_len + index] ^= key[index];
        }
        output
    }

    #[test]
    fn decrypt_and_encrypt_are_inverse() {
        let header = MvmzHeaderConfig::default();
        let plain = make_png(1000);
        let encrypted = manual_encrypt(&plain, KEY, &header);
        let decrypter = MvmzDecrypter::new(Some(KEY), header).unwrap();
        assert_eq!(decrypter.decrypt(&encrypted, true).unwrap(), plain);
        assert_eq!(decrypter.encrypt(&plain).unwrap(), encrypted);
    }

    #[test]
    fn streamed_body_decryption_matches_whole_buffer_decryption() {
        let header = MvmzHeaderConfig::default();
        let plain = make_png(257);
        let encrypted = manual_encrypt(&plain, KEY, &header);
        let decrypter = MvmzDecrypter::new(Some(KEY), header.clone()).unwrap();
        let expected = decrypter.decrypt(&encrypted, true).unwrap();
        for chunk_size in [1, 3, 15, 16, 17, 31, 64] {
            let body = &encrypted[header.header_len..];
            let mut actual = Vec::new();
            for (index, chunk) in body.chunks(chunk_size).enumerate() {
                let mut chunk = chunk.to_vec();
                decrypter
                    .decrypt_body_chunk(&mut chunk, (index * chunk_size) as u64)
                    .unwrap();
                actual.extend(chunk);
            }
            assert_eq!(actual, expected, "chunk size {chunk_size}");
        }
    }

    #[test]
    fn header_mismatch_is_explicit_and_can_be_overridden() {
        let header = MvmzHeaderConfig::default();
        let plain = make_png(64);
        let mut encrypted = manual_encrypt(&plain, KEY, &header);
        encrypted[0] ^= 0xff;
        let decrypter = MvmzDecrypter::new(Some(KEY), header).unwrap();
        assert_eq!(
            decrypter.decrypt(&encrypted, true).unwrap_err().code,
            "header_mismatch"
        );
        assert_eq!(decrypter.decrypt(&encrypted, false).unwrap(), plain);
    }

    #[test]
    fn png_restore_and_key_recovery_match_javascript() {
        let header = MvmzHeaderConfig::default();
        let plain = make_png(500);
        let encrypted = manual_encrypt(&plain, KEY, &header);
        assert_eq!(
            MvmzDecrypter::restore_png_header(&encrypted, &header).unwrap(),
            plain
        );
        assert_eq!(
            MvmzDecrypter::key_from_png(&encrypted, &header).unwrap(),
            KEY
        );
    }

    #[test]
    fn invalid_png_is_not_silently_recovered() {
        let header = MvmzHeaderConfig::default();
        let encrypted = manual_encrypt(&make_png(32), KEY, &header);
        let mut invalid = encrypted.clone();
        invalid[0] ^= 1;
        assert_eq!(
            MvmzDecrypter::restore_png_header(&invalid, &header)
                .unwrap_err()
                .code,
            "header_mismatch"
        );
        assert!(MvmzDecrypter::key_from_png(&encrypted[..20], &header).is_err());
    }

    #[test]
    fn custom_header_and_validation_errors() {
        let mut header = MvmzHeaderConfig::default();
        header.signature = "5250474d560000ff".into();
        let plain = make_png(64);
        let encrypted = manual_encrypt(&plain, KEY, &header);
        let decrypter = MvmzDecrypter::new(Some(KEY), header).unwrap();
        assert_eq!(decrypter.decrypt(&encrypted, true).unwrap(), plain);
        assert_eq!(
            MvmzDecrypter::new(Some("abcd"), MvmzHeaderConfig::default())
                .unwrap_err()
                .code,
            "invalid_key"
        );
        let invalid = MvmzHeaderConfig {
            signature: "00".into(),
            ..MvmzHeaderConfig::default()
        };
        assert_eq!(
            build_fake_header(&invalid).unwrap_err().code,
            "invalid_header"
        );
    }

    #[test]
    fn truncated_and_empty_files_fail_without_panicking() {
        let decrypter = MvmzDecrypter::new(Some(KEY), MvmzHeaderConfig::default()).unwrap();
        for length in [0, 1, 16, 31] {
            assert_eq!(
                decrypter.decrypt(&vec![0; length], false).unwrap_err().code,
                "truncated_file"
            );
        }
        assert_eq!(
            decrypter.encrypt(&[0; 8]).unwrap_err().code,
            "truncated_file"
        );
    }
}
