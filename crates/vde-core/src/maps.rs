use std::{fs::File, io, ops::DerefMut, sync::Arc};

pub trait Maps: Sync {
    fn lent(&self, file: &File, length: usize) -> io::Result<Arc<dyn AsRef<[u8]> + Send + Sync>>;

    fn filled(&self, file: File, length: usize) -> io::Result<Box<dyn DerefMut<Target = [u8]>>>;
}
