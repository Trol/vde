#[derive(Debug, Default)]
pub struct Bytes(pub Vec<u8>);

impl Bytes {
    pub fn boxed(kind: [u8; 4], fill: impl FnOnce(&mut Self)) -> Self {
        let mut bytes = Self::default();

        bytes.put(kind, fill);
        bytes
    }

    pub fn put(&mut self, kind: [u8; 4], fill: impl FnOnce(&mut Self)) -> &mut Self {
        let from = self.0.len();

        self.long(0).raw(&kind);
        fill(self);

        let length = (self.0.len() - from) as u32;

        self.0[from..from + 4].copy_from_slice(&length.to_be_bytes());
        self
    }

    pub fn put_whole(
        &mut self,
        kind: [u8; 4],
        version: u8,
        flags: u32,
        fill: impl FnOnce(&mut Self),
    ) -> &mut Self {
        self.put(kind, |bytes| {
            bytes.long(u32::from(version) << 24 | flags);
            fill(bytes);
        })
    }

    pub fn raw(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.extend(bytes);
        self
    }

    pub fn byte(&mut self, value: u8) -> &mut Self {
        self.raw(&[value])
    }

    pub fn short(&mut self, value: u16) -> &mut Self {
        self.raw(&value.to_be_bytes())
    }

    pub fn long(&mut self, value: u32) -> &mut Self {
        self.raw(&value.to_be_bytes())
    }

    pub fn longest(&mut self, value: u64) -> &mut Self {
        self.raw(&value.to_be_bytes())
    }

    pub fn nothing(&mut self, count: usize) -> &mut Self {
        self.0.resize(self.0.len() + count, 0);
        self
    }
}
