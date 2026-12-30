use std::{
    ffi::CString,
    fs,
    io::BufReader,
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant},
};

use pulseaudio::protocol::{
    AuthParams, AuthReply, ChannelVolume, Command, CommandReply, GetSinkInfo, MAX_VERSION, Prop,
    Props, ProtocolError, SetClientNameReply, SetDeviceMuteParams, SetDeviceVolumeParams, SinkInfo,
    SubscriptionMask, Volume, read_ack_message, read_command_message, read_reply_message,
    write_command_message,
};

use crate::patience::Patience;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    pub share: f32,
    pub is_muted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    Put(f32),
    Raise(f32),
    MuteOrNot,
    Changed(u32),
    Lost(u32),
}

#[derive(Clone, Debug)]
pub struct Mixer {
    asks: Sender<Asked>,
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("no sound server is running")]
    NoServer,
    #[error("the sound server could not be reached")]
    NotReached(#[from] std::io::Error),
    #[error("the sound server was not understood")]
    NotUnderstood(#[from] ProtocolError),
}

#[derive(Debug)]
struct Line {
    stream: BufReader<UnixStream>,
    version: u16,
    said: u32,
}

struct Server {
    asks: Line,
    hears: UnixStream,
}

impl Mixer {
    pub fn watched(told: impl Fn(Option<Sound>) -> bool + Send + 'static) -> Self {
        let (asks, asked) = channel();
        let mixer = Self { asks: asks.clone() };

        thread::spawn(move || keep_up(&asks, &asked, told));
        mixer
    }

    pub fn put(&self, share: f32) {
        let _ = self.asks.send(Asked::Put(share));
    }

    pub fn raise(&self, by: f32) {
        let _ = self.asks.send(Asked::Raise(by));
    }

    pub fn mute_or_not(&self) {
        let _ = self.asks.send(Asked::MuteOrNot);
    }
}

impl Line {
    fn reached() -> Result<Self, Error> {
        let path = pulseaudio::socket_path_from_env().ok_or(Error::NoServer)?;
        let cookie = pulseaudio::cookie_path_from_env()
            .and_then(|path| fs::read(path).ok())
            .unwrap_or_default();

        Self::greeted(UnixStream::connect(path)?, cookie)
    }

    fn greeted(stream: UnixStream, cookie: Vec<u8>) -> Result<Self, Error> {
        const PATIENCE: Duration = Duration::from_secs(5);

        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;

        let mut line = Self {
            stream: BufReader::new(stream),
            version: MAX_VERSION,
            said: 0,
        };

        let greeting = line.asked::<AuthReply>(&Command::Auth(AuthParams {
            version: MAX_VERSION,
            supports_shm: false,
            supports_memfd: false,
            cookie,
        }))?;
        let mut called = Props::new();

        line.version = MAX_VERSION.min(greeting.version);
        called.set(Prop::ApplicationName, c"VDE");
        line.asked::<SetClientNameReply>(&Command::SetClientName(called))?;
        Ok(line)
    }

    fn say(&mut self, command: &Command) -> Result<(), ProtocolError> {
        self.said = self.said.wrapping_add(1);
        write_command_message(self.stream.get_mut(), self.said, command, self.version)
    }

    fn asked<R: CommandReply>(&mut self, command: &Command) -> Result<R, ProtocolError> {
        self.say(command)?;
        read_reply_message(&mut self.stream, self.version).map(|(_, reply)| reply)
    }

    fn told(&mut self, command: &Command) -> Result<(), ProtocolError> {
        self.say(command)?;
        read_ack_message(&mut self.stream).map(|_| ())
    }

    fn sink(&mut self) -> Result<Option<SinkInfo>, ProtocolError> {
        let asked = self.asked(&Command::GetSinkInfo(GetSinkInfo {
            index: None,
            name: Some(CString::from(c"@DEFAULT_SINK@")),
        }));

        match asked {
            Ok(sink) => Ok(Some(sink)),
            Err(ProtocolError::ServerError(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn do_what_is(&mut self, asked: Asked) -> Result<(), ProtocolError> {
        let Some(sink) = self.sink()? else {
            return Ok(());
        };
        let loudest = share_of(&sink.cvolume);

        let share = match asked {
            Asked::Put(share) => share,
            Asked::Raise(by) => (loudest + by).min(loudest.max(1.0)),
            Asked::MuteOrNot => return self.mute(&sink, !sink.muted),
            Asked::Changed(_) | Asked::Lost(_) => return Ok(()),
        };

        let done = self.told(&Command::SetSinkVolume(SetDeviceVolumeParams {
            device_index: Some(sink.index),
            device_name: None,
            volume: as_loud_as(&sink.cvolume, share),
        }));

        heeded(done)?;

        if sink.muted && share > loudest {
            self.mute(&sink, false)?;
        }

        Ok(())
    }

    fn mute(&mut self, sink: &SinkInfo, is_muted: bool) -> Result<(), ProtocolError> {
        heeded(self.told(&Command::SetSinkMute(SetDeviceMuteParams {
            device_index: Some(sink.index),
            device_name: None,
            mute: is_muted,
        })))
    }

    fn hear(mut self, told: impl Fn() -> bool) -> Result<(), Error> {
        self.told(&Command::Subscribe(
            SubscriptionMask::SINK | SubscriptionMask::SERVER,
        ))?;
        self.stream.get_ref().set_read_timeout(None)?;

        while told() {
            read_command_message(&mut self.stream, self.version)?;
        }

        Ok(())
    }
}

impl Server {
    fn reached(asks: &Sender<Asked>, round: u32) -> Result<Self, Error> {
        let (line, listener) = (Line::reached()?, Line::reached()?);
        let hears = listener.stream.get_ref().try_clone()?;
        let asks = asks.clone();

        thread::spawn(move || {
            let _ = listener.hear(|| asks.send(Asked::Changed(round)).is_ok());
            let _ = asks.send(Asked::Lost(round));
        });

        Ok(Self { asks: line, hears })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.hears.shutdown(Shutdown::Both);
    }
}

fn keep_up(asks: &Sender<Asked>, asked: &Receiver<Asked>, told: impl Fn(Option<Sound>) -> bool) {
    let mut patience = Patience::default();

    for round in 0.. {
        if let Ok(mut server) = Server::reached(asks, round) {
            patience = Patience::default();

            if matches!(follow(&mut server.asks, asked, round, &told), Ok(())) {
                return;
            }
        }

        if !told(None) || !pass(asked, patience.waits()) {
            return;
        }
    }
}

fn pass(asked: &Receiver<Asked>, time: Duration) -> bool {
    let until = Instant::now() + time;

    loop {
        match asked.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

fn follow(
    line: &mut Line,
    asked: &Receiver<Asked>,
    round: u32,
    told: &impl Fn(Option<Sound>) -> bool,
) -> Result<(), Error> {
    loop {
        let sound = line.sink()?.map(|sink| Sound {
            share: share_of(&sink.cvolume),
            is_muted: sink.muted,
        });

        if !told(sound) {
            return Ok(());
        }

        let Ok(first) = asked.recv() else {
            return Ok(());
        };

        for asked in std::iter::once(first).chain(asked.try_iter()) {
            match asked {
                Asked::Lost(of) if of == round => return Err(Error::NoServer),
                Asked::Lost(_) | Asked::Changed(_) => {}
                asked => line.do_what_is(asked)?,
            }
        }
    }
}

fn heeded(done: Result<(), ProtocolError>) -> Result<(), ProtocolError> {
    match done {
        Err(ProtocolError::ServerError(_)) => Ok(()),
        done => done,
    }
}

fn share_of(volume: &ChannelVolume) -> f32 {
    let loudest = volume.channels().iter().map(Volume::as_u32).max();

    loudest.unwrap_or(0) as f32 / Volume::NORM.as_u32() as f32
}

fn as_loud_as(volume: &ChannelVolume, share: f32) -> ChannelVolume {
    let (now, share) = (share_of(volume), share.max(0.0));
    let mut louder = ChannelVolume::empty();

    for channel in volume.channels() {
        let raw = if now > 0.0 {
            channel.as_u32() as f32 * share / now
        } else {
            Volume::NORM.as_u32() as f32 * share
        };

        louder.push(Volume::from_u32_clamped(raw.round() as u32));
    }

    louder
}

#[cfg(test)]
mod tests {
    use std::{
        io::BufReader,
        os::unix::net::UnixStream,
        sync::mpsc::{Receiver, channel},
        thread::{self, JoinHandle},
        time::Duration,
    };

    use pulseaudio::protocol::{
        AuthReply, ChannelVolume, Command, MAX_VERSION, SetClientNameReply, SinkInfo, Volume,
        read_command_message, write_ack_message, write_reply_message,
    };

    use super::{Asked, Line, Sound, as_loud_as, follow, share_of};

    const PATIENCE: Duration = Duration::from_secs(5);
    const HALF: u32 = 0x8000;
    const QUARTER: u32 = 0x4000;

    fn volume(raw: &[u32]) -> ChannelVolume {
        let mut volume = ChannelVolume::empty();

        for raw in raw {
            volume.push(Volume::from_u32_clamped(*raw));
        }

        volume
    }

    fn serve(stream: UnixStream) -> JoinHandle<SinkInfo> {
        thread::spawn(move || {
            let mut stream = BufReader::new(stream);
            let mut sink = SinkInfo {
                index: 7,
                cvolume: volume(&[HALF, QUARTER]),
                ..SinkInfo::default()
            };

            while let Ok((said, command)) = read_command_message(&mut stream, MAX_VERSION) {
                let to = stream.get_mut();

                match command {
                    Command::Auth(_) => {
                        let greeting = AuthReply {
                            version: MAX_VERSION,
                            ..AuthReply::default()
                        };

                        write_reply_message(to, said, &greeting, MAX_VERSION).unwrap();
                    }

                    Command::SetClientName(_) => {
                        let known = SetClientNameReply { client_id: 1 };

                        write_reply_message(to, said, &known, MAX_VERSION).unwrap();
                    }

                    Command::GetSinkInfo(_) => {
                        write_reply_message(to, said, &sink, MAX_VERSION).unwrap();
                    }

                    Command::SetSinkVolume(asked) => {
                        assert_eq!(asked.device_index, Some(7));
                        sink.cvolume = asked.volume;
                        write_ack_message(to, said).unwrap();
                    }

                    Command::SetSinkMute(asked) => {
                        sink.muted = asked.mute;
                        write_ack_message(to, said).unwrap();
                    }

                    other => panic!("{other:?}"),
                }
            }

            sink
        })
    }

    fn heard(told: &Receiver<Option<Sound>>) -> Sound {
        told.recv_timeout(PATIENCE).unwrap().unwrap()
    }

    #[test]
    fn sound_is_raised_muted_and_heard_again_once_it_is_raised() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = serve(theirs);
        let (asks, asked) = channel();
        let (says, told) = channel();

        let follower = thread::spawn(move || {
            let mut line = Line::greeted(ours, Vec::new()).unwrap();

            follow(&mut line, &asked, 0, &|sound| says.send(sound).is_ok())
        });

        let half = Sound {
            share: 0.5,
            is_muted: false,
        };

        assert_eq!(heard(&told), half);

        asks.send(Asked::MuteOrNot).unwrap();
        assert_eq!(
            heard(&told),
            Sound {
                is_muted: true,
                ..half
            }
        );

        asks.send(Asked::Raise(0.25)).unwrap();
        assert_eq!(
            heard(&told),
            Sound {
                share: 0.75,
                is_muted: false,
            }
        );

        asks.send(Asked::Raise(0.5)).unwrap();
        assert_eq!(heard(&told).share, 1.0);

        asks.send(Asked::Lost(4)).unwrap();
        assert_eq!(heard(&told).share, 1.0);

        asks.send(Asked::Lost(0)).unwrap();
        assert!(follower.join().unwrap().is_err());

        let sink = server.join().unwrap();

        assert_eq!(sink.cvolume, volume(&[2 * HALF, HALF]));
    }

    #[test]
    fn one_side_stays_louder_than_the_other_and_silence_is_left_alike() {
        let uneven = volume(&[HALF, QUARTER]);

        assert_eq!(share_of(&uneven), 0.5);
        assert_eq!(as_loud_as(&uneven, 0.25), volume(&[QUARTER, QUARTER / 2]));
        assert_eq!(as_loud_as(&uneven, -1.0), volume(&[0, 0]));
        assert_eq!(as_loud_as(&volume(&[0, 0]), 0.5), volume(&[HALF, HALF]));
    }
}
