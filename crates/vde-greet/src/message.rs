use vde_core::Secret;

#[derive(Clone, Debug)]
pub enum Request {
    Begin { user: String },
    Answer(Secret),
    Start { session: String },
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Ask { prompt: String, is_hidden: bool },
    Granted,
    Refused,
    Starting,
    Cancelled,
    OutOfTurn,
}

#[cfg(test)]
mod tests {
    use vde_core::Secret;

    use super::Request;

    #[test]
    fn a_secret_is_never_written_out() {
        let request = Request::Answer(Secret::new("hunter2".to_owned()));

        assert!(!format!("{request:?}").contains("hunter2"));
    }
}
