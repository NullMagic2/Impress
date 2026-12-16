//! ECMA-376 font embedding: reverse the GUID's textual bytes and XOR the
//! first 32 bytes twice with that 16-byte key. The operation is symmetric.
pub(crate) fn obfuscate(data: &mut [u8], key: &str) -> Result<(), String> {
    if data.len() < 32 {
        return Err("Embedded font is shorter than 32 bytes".into());
    }
    let key = key.trim_matches(['{', '}']);
    if key.len() != 36 || [8, 13, 18, 23].iter().any(|i| key.as_bytes()[*i] != b'-') {
        return Err("Invalid embedded font key".into());
    }
    let hex: Vec<u8> = key.bytes().filter(|b| *b != b'-').collect();
    if hex.len() != 32 {
        return Err("Invalid embedded font key".into());
    }
    let mut bytes = [0u8; 16];
    for (i, pair) in hex.chunks_exact(2).enumerate() {
        let digit = |b: u8| {
            (b as char)
                .to_digit(16)
                .ok_or_else(|| "Invalid embedded font key".to_owned())
        };
        bytes[15 - i] = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    for i in 0..32 {
        data[i] ^= bytes[i % 16];
    }
    Ok(())
}
