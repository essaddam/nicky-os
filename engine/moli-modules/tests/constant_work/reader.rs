use super::{AUTHORS, PAYLOAD_BYTES, PER_AUTHOR, TOPIC};
use anyhow::{Result, ensure};

pub fn body(writer: usize, sequence: usize) -> [u8; PAYLOAD_BYTES] {
    let mut bytes = [u8::try_from(writer).expect("four writers"); PAYLOAD_BYTES];
    let identity = u64::try_from(writer * PER_AUTHOR + sequence).expect("fixed identity domain");
    bytes[..8].copy_from_slice(&identity.to_be_bytes());
    bytes
}
#[derive(Debug, Default)]
pub struct Reader {
    pub next: [usize; AUTHORS],
    pub raw: usize,
}
impl Reader {
    pub fn unique(&self) -> usize {
        self.next.iter().sum()
    }
    pub fn accept(&mut self, topic: &str, bytes: &[u8]) -> Result<usize> {
        self.raw += 1;
        ensure!(topic == TOPIC, "unexpected topic");
        ensure!(bytes.len() == PAYLOAD_BYTES, "payload size mismatch");
        let identity = u64::from_be_bytes(bytes[..8].try_into()?);
        let identity = usize::try_from(identity)?;
        let writer = identity / PER_AUTHOR;
        let sequence = identity % PER_AUTHOR;
        ensure!(writer < AUTHORS, "unknown writer");
        ensure!(bytes == body(writer, sequence), "payload content mismatch");
        let expected = self.next[writer];
        ensure!(
            sequence == expected,
            "sequence mismatch for writer {writer}: expected {expected}, received {sequence}"
        );
        self.next[writer] += 1;
        Ok(writer)
    }
}
