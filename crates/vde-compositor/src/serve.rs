use std::{collections::HashMap, io, os::fd::AsFd, time::Duration};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
    net::sockopt::socket_acceptconn,
    time::{ClockId, clock_gettime},
};
use vde_input::{Command, Keyboard};
use vde_kms::cards;
use vde_seat::{Control, DeviceId, Event, Seat};
use vde_theme::{Appearance, Theme};

use crate::{
    error::{Error, Result},
    graphics::Graphics,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Seat,
    Card { device: DeviceId },
    Drawing { card: DeviceId, monitor: usize },
    Keyboard { device: DeviceId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Course {
    Stay,
    Leave,
}

struct Server {
    graphics: Vec<Graphics>,
    keyboards: HashMap<DeviceId, Keyboard>,
    control: Control,
}

pub fn served() -> Result<()> {
    if !matches!(socket_acceptconn(io::stdin()), Ok(true)) {
        return Err(Error::NoSocket);
    }

    let mut server = Server::over(Seat::current()?.controlled()?)?;

    while server.turn()? == Course::Stay {}

    Ok(())
}

impl Server {
    fn over(control: Control) -> Result<Self> {
        let ground = Theme::of(Appearance::default()).ground;
        let mut graphics = Vec::new();

        for path in cards()? {
            match Graphics::open(&control, &path, ground) {
                Ok(opened) => graphics.push(opened),

                Err(error) => tracing::warn!(
                    card = %path.display(),
                    error = &error as &dyn std::error::Error,
                    "a graphics card is not used"
                ),
            }
        }

        let mut server = Self {
            graphics,
            keyboards: HashMap::new(),
            control,
        };

        server.needs_a_screen()?;
        server.find_keyboards()?;
        Ok(server)
    }

    fn turn(&mut self) -> Result<Course> {
        let now = now();
        let start = self
            .graphics
            .iter_mut()
            .filter_map(|graphics| graphics.next_start(now))
            .min();

        for source in self.wait(start.map(|start| start.saturating_sub(now)))? {
            if self.hear(source)? == Course::Leave {
                return Ok(Course::Leave);
            }
        }

        let now = self::now();

        for graphics in &mut self.graphics {
            graphics.draw(now)?;
        }

        self.needs_a_screen()?;
        Ok(Course::Stay)
    }

    fn wait(&self, patience: Option<Duration>) -> Result<Vec<Source>> {
        let mut sources = vec![(Source::Seat, self.control.as_fd())];

        for graphics in &self.graphics {
            let card = graphics.id;

            sources.push((Source::Card { device: card }, graphics.card.as_fd()));

            for (monitor, drawing) in graphics.monitors.iter().enumerate() {
                if let Some(drawing) = drawing.drawing() {
                    sources.push((Source::Drawing { card, monitor }, drawing));
                }
            }
        }

        for (device, keyboard) in &self.keyboards {
            sources.push((Source::Keyboard { device: *device }, keyboard.as_fd()));
        }

        let mut polled: Vec<_> = sources
            .iter()
            .map(|(_, fd)| PollFd::from_borrowed_fd(*fd, PollFlags::IN))
            .collect();
        let patience = patience.and_then(|patience| Timespec::try_from(patience).ok());

        match poll(&mut polled, patience.as_ref()) {
            Ok(_) => {}
            Err(Errno::INTR) => return Ok(Vec::new()),
            Err(errno) => {
                return Err(Error::Waiting {
                    source: errno.into(),
                });
            }
        }

        Ok(sources
            .iter()
            .zip(&polled)
            .filter(|(_, polled)| !polled.revents().is_empty())
            .map(|((source, _), _)| *source)
            .collect())
    }

    fn hear(&mut self, source: Source) -> Result<Course> {
        match source {
            Source::Seat => {
                for event in self.control.events()? {
                    self.hear_the_seat(event)?;
                }
            }

            Source::Card { device } => {
                if let Some(graphics) = self.graphics_of(device) {
                    graphics.hear_flips()?;
                }
            }

            Source::Drawing { card, monitor } => {
                let drawn = self
                    .graphics_of(card)
                    .and_then(|graphics| graphics.monitors.get_mut(monitor));

                if let Some(monitor) = drawn {
                    monitor.was_drawn(now());
                }
            }

            Source::Keyboard { device } => return Ok(self.hear_a_keyboard(device)),
        }

        Ok(Course::Stay)
    }

    fn hear_the_seat(&mut self, event: Event) -> Result<()> {
        match event {
            Event::GivenUp { device } => {
                self.keyboards.remove(&device);

                if let Some(graphics) = self.graphics_of(device) {
                    graphics.was_given_up();
                }
            }

            Event::Gone { device } => {
                self.keyboards.remove(&device);
                self.graphics.retain(|graphics| graphics.id != device);
                self.needs_a_screen()?;
            }

            Event::Back { device, fd } => match self.graphics_of(device) {
                Some(graphics) => graphics.came_back()?,

                None => match Keyboard::over(fd) {
                    Ok(Some(keyboard)) => {
                        self.keyboards.insert(device, keyboard);
                    }

                    Ok(None) => {}
                    Err(error) => tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        "a keyboard did not come back"
                    ),
                },
            },
        }

        Ok(())
    }

    fn hear_a_keyboard(&mut self, device: DeviceId) -> Course {
        let Some(keyboard) = self.keyboards.get_mut(&device) else {
            return Course::Stay;
        };

        let commands = keyboard.commands().unwrap_or_else(|error| {
            tracing::debug!(
                error = &error as &dyn std::error::Error,
                "a keyboard is no longer read"
            );
            self.keyboards.remove(&device);
            Vec::new()
        });

        for command in commands {
            match command {
                Command::Leave => return Course::Leave,

                Command::SwitchTo { console } => {
                    if let Err(error) = self.control.switch_to(console) {
                        tracing::warn!(
                            console,
                            error = &error as &dyn std::error::Error,
                            "the console was not switched"
                        );
                    }
                }
            }
        }

        Course::Stay
    }

    fn find_keyboards(&mut self) -> Result<()> {
        for path in vde_input::nodes()? {
            let taken = match self.control.take(&path) {
                Ok(taken) => taken,

                Err(error) => {
                    tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        "an input device is not used"
                    );
                    continue;
                }
            };

            match Keyboard::over(taken.fd) {
                Ok(Some(keyboard)) => {
                    self.keyboards.insert(taken.id, keyboard);
                }

                Err(_) if !taken.is_active => {}
                Ok(None) | Err(_) => self.control.let_go(taken.id)?,
            }
        }

        Ok(())
    }

    fn graphics_of(&mut self, device: DeviceId) -> Option<&mut Graphics> {
        self.graphics
            .iter_mut()
            .find(|graphics| graphics.id == device)
    }

    fn needs_a_screen(&self) -> Result<()> {
        self.graphics
            .iter()
            .any(|graphics| !graphics.monitors.is_empty())
            .then_some(())
            .ok_or(Error::NoScreen)
    }
}

fn now() -> Duration {
    Duration::try_from(clock_gettime(ClockId::Monotonic)).unwrap_or_default()
}
