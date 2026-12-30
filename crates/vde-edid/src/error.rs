pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("an EDID is whole blocks of 128 bytes, and this one is {length} bytes")]
    Length { length: usize },
    #[error("the EDID does not begin as one does")]
    Header,
    #[error("the first block of the EDID does not add up")]
    Checksum,
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
