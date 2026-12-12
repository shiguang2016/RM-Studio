#[derive(Debug, Clone)]
pub struct RgssDecryptor {
    key: u32,
    position: u64,
}

impl RgssDecryptor {
    pub fn new(data_key: u32) -> Self {
        Self {
            key: data_key,
            position: 0,
        }
    }

    pub fn decrypt_chunk(&mut self, data: &[u8]) -> Vec<u8> {
        let mut output = data.to_vec();
        self.decrypt_in_place(&mut output);
        output
    }

    pub fn decrypt_in_place(&mut self, data: &mut [u8]) {
        for byte in data {
            if self.position % 4 == 0 && self.position != 0 {
                self.key = self.key.wrapping_mul(7).wrapping_add(3);
            }
            let shift = (self.position % 4) * 8;
            *byte ^= ((self.key >> shift) & 0xff) as u8;
            self.position += 1;
        }
    }
}

pub fn decrypt_data(data: &[u8], data_key: u32) -> Vec<u8> {
    RgssDecryptor::new(data_key).decrypt_chunk(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_reference_byte_vector() {
        let plain: Vec<u8> = (0..10).collect();
        let encrypted = [5, 2, 0, 2, 34, 16, 8, 0, 5, 157];
        assert_eq!(decrypt_data(&plain, 0x0102_0305), encrypted);
        assert_eq!(decrypt_data(&encrypted, 0x0102_0305), plain);
    }

    #[test]
    fn arbitrary_chunk_boundaries_match_whole_buffer_decryption() {
        let input: Vec<u8> = (0..=255).collect();
        let expected = decrypt_data(&input, 0xdead_beef);
        for chunk_size in [1, 2, 3, 4, 5, 7, 16, 31] {
            let mut decryptor = RgssDecryptor::new(0xdead_beef);
            let mut actual = Vec::new();
            for chunk in input.chunks(chunk_size) {
                actual.extend(decryptor.decrypt_chunk(chunk));
            }
            assert_eq!(actual, expected, "chunk size {chunk_size}");
        }
    }
}
