/// Computes the RFC 1950 Adler-32 checksum matching `java.util.zip.Adler32`.
#[must_use]
pub fn adler32(bytes: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    // 5552 is the largest n such that 255*n*(n+1)/2 + (n+1)*(MOD_ADLER-1) <= u32::MAX.
    const CHUNK_SIZE: usize = 5552;
    let mut s1 = 1_u32;
    let mut s2 = 0_u32;
    for chunk in bytes.chunks(CHUNK_SIZE) {
        for &byte in chunk {
            s1 += u32::from(byte);
            s2 += s1;
        }
        s1 %= MOD_ADLER;
        s2 %= MOD_ADLER;
    }
    (s2 << 16) | s1
}
