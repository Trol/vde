use std::{fmt, time::Duration};

use smb2::{ClientConfig, SmbClient};

use crate::error::{Error, Result};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Login {
    pub name: String,
    pub password: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    pub about: String,
}

impl fmt::Debug for Login {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Login")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Login {
    pub fn of_a_guest() -> Self {
        Self {
            name: "Guest".to_owned(),
            password: String::new(),
        }
    }

    pub fn domain_and_name(&self) -> (&str, &str) {
        self.name.split_once('\\').unwrap_or(("", &self.name))
    }
}

pub fn shares_of(host: &str, login: &Login) -> Result<Vec<Share>> {
    let listed = smol::block_on(async {
        SmbClient::connect(meant(host, login))
            .await?
            .list_shares()
            .await
    });
    let mut shares: Vec<Share> = listed
        .map_err(|source| Error::told_by(host, None, source))?
        .into_iter()
        .map(|share| Share {
            name: share.name,
            about: share.comment,
        })
        .collect();

    shares.sort_by_cached_key(|share| share.name.to_lowercase());
    Ok(shares)
}

pub fn try_the_door(host: &str, share: &str, login: &Login) -> Result<()> {
    let opened = smol::block_on(async {
        let mut client = SmbClient::connect(meant(host, login)).await?;

        let tree = client.connect_share(share).await?;

        client.disconnect_share(&tree).await
    });

    opened.map_err(|source| Error::told_by(host, Some(share), source))
}

fn meant(host: &str, login: &Login) -> ClientConfig {
    const PORT: u16 = 445;
    const LONGEST: Duration = Duration::from_secs(10);

    let (domain, name) = login.domain_and_name();
    let addr = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{PORT}")
    } else {
        format!("{host}:{PORT}")
    };

    ClientConfig {
        addr,
        timeout: LONGEST,
        username: name.to_owned(),
        password: login.password.clone(),
        domain: domain.to_owned(),
        response_timeout: Some(LONGEST),
        ..ClientConfig::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{Login, shares_of};
    use crate::Error;

    #[test]
    fn a_name_may_say_which_domain_it_is_of_and_a_password_is_never_told() {
        let login = Login {
            name: r"WORK\someone".to_owned(),
            password: "secret".to_owned(),
        };

        assert_eq!(login.domain_and_name(), ("WORK", "someone"));
        assert!(!format!("{login:?}").contains("secret"));
    }

    #[test]
    fn a_host_that_shares_nothing_does_not_answer() {
        let listed = shares_of("127.0.0.77", &Login::default());

        assert!(matches!(listed, Err(Error::NoAnswer { .. })), "{listed:?}");
    }
}
