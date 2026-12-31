use std::num::TryFromIntError;

/// Makes a WAV file with 16 bits for each sample.
///
/// Fails when the sound is too long for the format, which is at 4 gigabytes.
pub fn stereo(frames: &[(f32, f32)], rate: u32) -> Result<Vec<u8>, TryFromIntError> {
    let length = u32::try_from(frames.len() * 4)?;
    let whole = u32::try_from(frames.len() * 4 + 36)?;
    let mut file = Vec::with_capacity(frames.len() * 4 + 44);
    file.extend(b"RIFF");
    file.extend(whole.to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    // Uncompressed, with two channels.
    file.extend([1, 0, 2, 0]);
    file.extend(rate.to_le_bytes());
    file.extend((rate * 4).to_le_bytes());
    // Four bytes for each frame, and 16 bits for each sample.
    file.extend([4, 0, 16, 0]);
    file.extend(b"data");
    file.extend(length.to_le_bytes());
    for (left, right) in frames {
        for side in [left, right] {
            #[expect(clippy::cast_possible_truncation, reason = "it is limited first")]
            let value = (side.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
            file.extend(value.to_le_bytes());
        }
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_describes_the_sound() {
        let file = stereo(&[(0.0, 1.0), (-1.0, 2.0)], 44_100).unwrap();
        assert_eq!(file.len(), 52);
        assert_eq!(file[4..8], 44_u32.to_le_bytes());
        assert_eq!(file[24..28], 44_100_u32.to_le_bytes());
        assert_eq!(file[44..], [0, 0, 0xFF, 0x7F, 0x01, 0x80, 0xFF, 0x7F]);
    }
}
