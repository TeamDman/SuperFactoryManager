use super::symbol_server_client_frame::SymbolServerClientFrame;
use super::symbol_server_frame::SymbolServerFrame;
use super::symbol_server_protocol_error::SymbolServerProtocolError;
use facet::Facet;
use std::io::ErrorKind;
use std::io::Read;
use std::io::Write;

/// Encode one client frame including its u32 little-endian length prefix.
///
/// # Errors
///
/// Returns an error when JSON encoding fails or the payload exceeds `maximum`.
pub fn encode_symbol_server_client_frame(
    frame: &SymbolServerClientFrame,
    maximum: usize,
) -> Result<Vec<u8>, SymbolServerProtocolError> {
    encode_frame(frame, maximum)
}

/// Encode one server frame including its u32 little-endian length prefix.
///
/// # Errors
///
/// Returns an error when JSON encoding fails or the payload exceeds `maximum`.
pub fn encode_symbol_server_frame(
    frame: &SymbolServerFrame,
    maximum: usize,
) -> Result<Vec<u8>, SymbolServerProtocolError> {
    encode_frame(frame, maximum)
}

/// Read and decode one client frame. Clean EOF before a header returns `None`.
///
/// # Errors
///
/// Returns an error for I/O failure, truncation, an invalid length, or invalid JSON.
pub fn read_symbol_server_client_frame(
    reader: &mut impl Read,
    maximum: usize,
) -> Result<Option<SymbolServerClientFrame>, SymbolServerProtocolError> {
    read_frame(reader, maximum)
}

/// Read and decode one server frame. Clean EOF before a header returns `None`.
///
/// # Errors
///
/// Returns an error for I/O failure, truncation, an invalid length, or invalid JSON.
pub fn read_symbol_server_frame(
    reader: &mut impl Read,
    maximum: usize,
) -> Result<Option<SymbolServerFrame>, SymbolServerProtocolError> {
    read_frame(reader, maximum)
}

/// Write and flush one server frame.
///
/// # Errors
///
/// Returns an error for encoding, bounds, or I/O failure.
pub fn write_symbol_server_frame(
    writer: &mut impl Write,
    frame: &SymbolServerFrame,
    maximum: usize,
) -> Result<(), SymbolServerProtocolError> {
    write_frame(writer, frame, maximum)
}

fn encode_frame<T: Facet<'static>>(
    value: &T,
    maximum: usize,
) -> Result<Vec<u8>, SymbolServerProtocolError> {
    let payload = facet_json::to_string(value)
        .map_err(|error| SymbolServerProtocolError::Encode(error.to_string()))?
        .into_bytes();
    validate_frame_length(payload.len(), maximum)?;
    let length = u32::try_from(payload.len()).map_err(|_conversion_error| {
        SymbolServerProtocolError::FrameLengthOverflow {
            length: payload.len(),
        }
    })?;
    let mut framed = Vec::with_capacity(4 + payload.len());
    framed.extend_from_slice(&length.to_le_bytes());
    framed.extend_from_slice(&payload);
    Ok(framed)
}

fn read_frame<T: Facet<'static>>(
    reader: &mut impl Read,
    maximum: usize,
) -> Result<Option<T>, SymbolServerProtocolError> {
    let mut header = [0_u8; 4];
    let header_bytes = read_until_full(reader, &mut header)?;
    if header_bytes == 0 {
        return Ok(None);
    }
    if header_bytes != header.len() {
        return Err(SymbolServerProtocolError::TruncatedHeader {
            received: header_bytes,
        });
    }
    let length = u32::from_le_bytes(header) as usize;
    validate_frame_length(length, maximum)?;
    let mut payload = vec![0_u8; length];
    let payload_bytes = read_until_full(reader, &mut payload)?;
    if payload_bytes != length {
        return Err(SymbolServerProtocolError::TruncatedPayload {
            expected: length,
            received: payload_bytes,
        });
    }
    facet_json::from_slice(&payload)
        .map(Some)
        .map_err(|error| SymbolServerProtocolError::Decode(error.to_string()))
}

fn write_frame<T: Facet<'static>>(
    writer: &mut impl Write,
    value: &T,
    maximum: usize,
) -> Result<(), SymbolServerProtocolError> {
    writer.write_all(&encode_frame(value, maximum)?)?;
    writer.flush()?;
    Ok(())
}

fn validate_frame_length(length: usize, maximum: usize) -> Result<(), SymbolServerProtocolError> {
    if length == 0 {
        return Err(SymbolServerProtocolError::EmptyFrame);
    }
    if length > maximum {
        return Err(SymbolServerProtocolError::FrameTooLarge { length, maximum });
    }
    if u32::try_from(length).is_err() {
        return Err(SymbolServerProtocolError::FrameLengthOverflow { length });
    }
    Ok(())
}

fn read_until_full(
    reader: &mut impl Read,
    buffer: &mut [u8],
) -> Result<usize, SymbolServerProtocolError> {
    let mut received = 0;
    while received < buffer.len() {
        match reader.read(&mut buffer[received..]) {
            Ok(0) => break,
            Ok(count) => received += count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(SymbolServerProtocolError::Io(error)),
        }
    }
    Ok(received)
}
