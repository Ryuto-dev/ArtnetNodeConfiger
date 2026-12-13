//! Standard CRC-16/MODBUS calculation with big-endian wire serialization.

/// Computes standard CRC-16/MODBUS (`poly = 0xA001`, `init = 0xFFFF`, reflected).
pub fn crc16_modbus(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

/// Computes CRC-16/MODBUS and returns the two bytes in big-endian order (high byte first).
pub fn crc16_modbus_be(data: &[u8]) -> [u8; 2] {
    crc16_modbus(data).to_be_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reference_vector() {
        let input = [
            0x03, 0x00, 0x00, 0x18, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x90, 0x00, 0x00,
            0x00, 0x00, 0xa4, 0xd3, 0x16, 0x06,
        ];
        assert_eq!(crc16_modbus(&input), 0x4DEB);
        assert_eq!(crc16_modbus_be(&input), [0x4D, 0xEB]);
    }
}
