use std::time::Duration;

use pulseaudio::protocol::{
    ChannelMap, ChannelVolume, Command, CreatePlaybackStreamReply, DEFAULT_SINK,
    PlaybackStreamParams, Prop, Props, SampleFormat, SampleSpec, read_command_message,
    write_memblock,
};

use crate::sound::{Error, Line};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clip {
    pub rate: u32,
    pub channels: u8,
    pub samples: Vec<i16>,
}

impl Line {
    fn plays(&mut self, clip: &Clip) -> Result<(), Error> {
        const LONGEST_SILENCE: Duration = Duration::from_secs(15);
        const MOST_AT_ONCE: usize = 32 * 1024;

        let channels = clip.channels;
        let channel_map = match channels {
            1 => ChannelMap::mono(),
            2 => ChannelMap::stereo(),
            _ => return Err(Error::Channels { channels }),
        };
        let mut props = Props::new();

        props.set(Prop::MediaRole, c"event");
        props.set(Prop::MediaName, c"Notification");

        let stream = self.asked::<CreatePlaybackStreamReply>(&Command::CreatePlaybackStream(
            PlaybackStreamParams {
                sample_spec: SampleSpec {
                    format: SampleFormat::S16Le,
                    channels,
                    sample_rate: clip.rate,
                },
                channel_map,
                cvolume: Some(ChannelVolume::norm(channels)),
                sink_name: Some(DEFAULT_SINK.to_owned()),
                props,
                ..PlaybackStreamParams::default()
            },
        ))?;

        let bytes: Vec<u8> = clip
            .samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        let mut left = bytes.as_slice();
        let mut wanted = stream.requested_bytes as usize;

        self.stream
            .get_ref()
            .set_read_timeout(Some(LONGEST_SILENCE))?;

        loop {
            let (now, later) = left.split_at(wanted.min(left.len()));

            for part in now.chunks(MOST_AT_ONCE) {
                write_memblock(self.stream.get_mut(), stream.channel, part, 0)?;
            }

            left = later;

            if left.is_empty() {
                break;
            }

            wanted = loop {
                match read_command_message(&mut self.stream, self.version)?.1 {
                    Command::Request(asked) if asked.channel == stream.channel => {
                        break asked.length as usize;
                    }

                    Command::Error(why) => return Err(Error::NotPlayed { why }),
                    _ => {}
                }
            };
        }

        self.say(&Command::DrainPlaybackStream(stream.channel))?;

        loop {
            match read_command_message(&mut self.stream, self.version)? {
                (said, Command::Reply) if said == self.said => return Ok(()),
                (_, Command::Error(why)) => return Err(Error::NotPlayed { why }),
                _ => {}
            }
        }
    }
}

pub fn play(clip: &Clip) -> Result<(), Error> {
    if clip.samples.is_empty() {
        return Ok(());
    }

    Line::reached()?.plays(clip)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Cursor, Read},
        os::unix::net::UnixStream,
        thread::{self, JoinHandle},
    };

    use pulseaudio::protocol::{
        AuthReply, Command, CreatePlaybackStreamReply, MAX_VERSION, Prop, PulseError, Request,
        SetClientNameReply, read_command_message, read_descriptor, write_ack_message,
        write_command_message, write_error, write_reply_message,
    };

    use super::Clip;
    use crate::sound::{Error, Line};

    const CHANNEL: u32 = 4;
    const AT_ONCE: u32 = 1000;

    #[derive(Default)]
    struct Heard {
        role: Option<Vec<u8>>,
        bytes: Vec<u8>,
        is_drained: bool,
    }

    fn serve(mut stream: UnixStream, is_refusing: bool) -> JoinHandle<Heard> {
        thread::spawn(move || {
            const HEADER: usize = 20;

            let mut heard = Heard::default();

            loop {
                let mut header = [0; HEADER];

                if stream.read_exact(&mut header).is_err() {
                    return heard;
                }

                let descriptor = read_descriptor(&mut header.as_slice()).unwrap();
                let mut payload = vec![0; descriptor.length as usize];

                stream.read_exact(&mut payload).unwrap();

                if descriptor.channel == CHANNEL {
                    heard.bytes.extend_from_slice(&payload);

                    let asks = Command::Request(Request {
                        channel: CHANNEL,
                        length: AT_ONCE,
                    });

                    write_command_message(&mut stream, u32::MAX, &asks, MAX_VERSION).unwrap();
                    continue;
                }

                let mut whole = Cursor::new([header.as_slice(), &payload].concat());

                let (said, command) = read_command_message(&mut whole, MAX_VERSION).unwrap();

                match command {
                    Command::Auth(_) => {
                        let greeting = AuthReply {
                            version: MAX_VERSION,
                            ..AuthReply::default()
                        };

                        write_reply_message(&mut stream, said, &greeting, MAX_VERSION).unwrap();
                    }

                    Command::SetClientName(_) => {
                        let known = SetClientNameReply { client_id: 1 };

                        write_reply_message(&mut stream, said, &known, MAX_VERSION).unwrap();
                    }

                    Command::CreatePlaybackStream(_) if is_refusing => {
                        write_error(&mut stream, said, &PulseError::AccessDenied).unwrap();
                    }

                    Command::CreatePlaybackStream(asked) => {
                        heard.role = asked.props.get(Prop::MediaRole).map(|role| role.to_vec());

                        let made = CreatePlaybackStreamReply {
                            channel: CHANNEL,
                            requested_bytes: AT_ONCE,
                            sample_spec: asked.sample_spec,
                            channel_map: asked.channel_map,
                            ..CreatePlaybackStreamReply::default()
                        };

                        write_reply_message(&mut stream, said, &made, MAX_VERSION).unwrap();
                    }

                    Command::DrainPlaybackStream(CHANNEL) => {
                        heard.is_drained = true;
                        write_ack_message(&mut stream, said).unwrap();
                    }

                    other => panic!("{other:?}"),
                }
            }
        })
    }

    fn clip() -> Clip {
        Clip {
            rate: 8000,
            channels: 1,
            samples: (0..1800).collect(),
        }
    }

    #[test]
    fn a_sound_is_handed_over_as_fast_as_it_is_asked_for_and_heard_to_its_end() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = serve(theirs, false);

        Line::greeted(ours, Vec::new())
            .unwrap()
            .plays(&clip())
            .unwrap();

        let heard = server.join().unwrap();
        let sent: Vec<u8> = clip()
            .samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();

        assert_eq!(heard.bytes, sent);
        assert!(heard.is_drained);
        assert_eq!(heard.role.as_deref(), Some(b"event\0".as_slice()));
    }

    #[test]
    fn a_server_that_will_not_play_and_a_sound_of_many_channels_are_told_of() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let _server = serve(theirs, true);
        let mut line = Line::greeted(ours, Vec::new()).unwrap();
        let surround = Clip {
            channels: 6,
            ..clip()
        };

        assert!(matches!(
            line.plays(&surround),
            Err(Error::Channels { channels: 6 })
        ));
        assert!(matches!(line.plays(&clip()), Err(Error::NotUnderstood(_))));
    }
}
