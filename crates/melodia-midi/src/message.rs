/// What a device says about its keys. Layers and split keyboards use several
/// channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Message {
    Press {
        channel: u8,
        key: u8,
        velocity: u8,
    },
    Release {
        channel: u8,
        key: u8,
    },
    /// Every key of the channel is up again.
    ReleaseAll {
        channel: u8,
    },
}

impl Message {
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        let [status, key, second] = *bytes else {
            return None;
        };
        if key > 127 || second > 127 {
            return None;
        }
        let channel = status & 0x0F;
        match status {
            0x80..=0x8F => Some(Self::Release { channel, key }),
            // Many keyboards send a press without force for a release.
            0x90..=0x9F if second == 0 => Some(Self::Release { channel, key }),
            0x90..=0x9F => Some(Self::Press {
                channel,
                key,
                velocity: second,
            }),
            // "All sound off" and "all notes off".
            0xB0..=0xBF if matches!(key, 120 | 123) => Some(Self::ReleaseAll { channel }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_read() {
        let press = Message::Press {
            channel: 15,
            key: 60,
            velocity: 100,
        };
        assert_eq!(Message::read(&[0x9F, 60, 100]), Some(press));
        let release = Message::Release {
            channel: 3,
            key: 60,
        };
        assert_eq!(Message::read(&[0x93, 60, 0]), Some(release));
        assert_eq!(Message::read(&[0x83, 60, 64]), Some(release));
        let all = Message::ReleaseAll { channel: 0 };
        assert_eq!(Message::read(&[0xB0, 123, 0]), Some(all));
    }

    #[test]
    fn other_messages_are_left_out() {
        // The pedal, a new sound, active sensing and a broken message.
        for bytes in [&[0xB0, 64, 127][..], &[0xC0, 5], &[0xFE], &[0x90, 200, 1]] {
            assert_eq!(Message::read(bytes), None);
        }
    }
}
