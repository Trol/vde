use std::{io, path::PathBuf};

use vde_core::Size;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} is not a regular file", path.display())]
    NotAFile { path: PathBuf },
    #[error("{} is larger than {most} bytes", path.display())]
    TooBig { path: PathBuf, most: u64 },
    #[error("a picture of {} by {} is too large", size.width, size.height)]
    TooLarge { size: Size },
    #[error("this is no PNG, JPEG, WebP or SVG picture")]
    Unknown,
    #[error("a PNG picture is broken")]
    Png {
        #[source]
        source: Box<png::DecodingError>,
    },
    #[error("a JPEG picture is broken")]
    Jpeg {
        #[source]
        source: Box<zune_jpeg::errors::DecodeErrors>,
    },
    #[error("a WebP picture is broken")]
    WebP {
        #[source]
        source: Box<image_webp::DecodingError>,
    },
    #[error("an SVG picture is broken")]
    Svg {
        #[source]
        source: Box<resvg::usvg::Error>,
    },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
