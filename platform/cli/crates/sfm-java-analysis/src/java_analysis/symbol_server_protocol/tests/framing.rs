use super::super::super::JavaInteractionMapResult;
use super::super::frame_io::encode_symbol_server_client_frame;
use super::super::frame_io::encode_symbol_server_frame;
use super::super::frame_io::read_symbol_server_client_frame;
use super::super::frame_io::read_symbol_server_frame;
use super::super::schema::DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES;
use super::super::schema::SYMBOL_SERVER_CANCEL_SCHEMA;
use super::super::schema::SYMBOL_SERVER_DEFINITION_SCHEMA;
use super::super::schema::SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA;
use super::super::schema::SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA;
use super::super::symbol_server_client_frame::SymbolServerClientFrame;
use super::super::symbol_server_frame::SymbolServerFrame;
use super::super::symbol_server_protocol_error::SymbolServerProtocolError;
use super::fixtures::definition_request;
use super::fixtures::definition_result;
use super::fixtures::hello;
use super::fixtures::interaction_map_request;
use super::fixtures::usage_request;
use super::fixtures::usage_result;
use std::io;
use std::io::Cursor;
use std::io::Read;

struct ChunkedReader {
    inner: Cursor<Vec<u8>>,
    maximum_chunk: usize,
}

impl Read for ChunkedReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = buf.len().min(self.maximum_chunk);
        self.inner.read(&mut buf[..count])
    }
}

#[test]
fn fragmented_unicode_frame_round_trips() {
    let expected = hello();
    let bytes = encode_symbol_server_client_frame(&expected, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
        .expect("encode frame");
    let mut reader = ChunkedReader {
        inner: Cursor::new(bytes),
        maximum_chunk: 1,
    };

    let actual =
        read_symbol_server_client_frame(&mut reader, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("read frame")
            .expect("one frame");

    assert_eq!(actual, expected);
    assert!(
        read_symbol_server_client_frame(&mut reader, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("clean EOF")
            .is_none()
    );
}

#[test]
fn coalesced_frames_are_read_independently() {
    let first = hello();
    let second = SymbolServerClientFrame::ping(42);
    let mut bytes =
        encode_symbol_server_client_frame(&first, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("first frame");
    bytes.extend(
        encode_symbol_server_client_frame(&second, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("second frame"),
    );
    let mut reader = Cursor::new(bytes);

    assert_eq!(
        read_symbol_server_client_frame(&mut reader, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("first read"),
        Some(first)
    );
    assert_eq!(
        read_symbol_server_client_frame(&mut reader, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("second read"),
        Some(second)
    );
}

#[test]
fn definition_request_and_terminal_result_round_trip_as_framed_json() {
    let request = definition_request();
    let client_frame = SymbolServerClientFrame::definition(request.clone());
    let client_bytes =
        encode_symbol_server_client_frame(&client_frame, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("definition request frame");
    assert_eq!(
        read_symbol_server_client_frame(
            &mut Cursor::new(client_bytes),
            DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES,
        )
        .expect("decode definition request"),
        Some(client_frame)
    );

    let server_frame = SymbolServerFrame::DefinitionResult {
        schema: SYMBOL_SERVER_DEFINITION_SCHEMA.to_owned(),
        result: Box::new(definition_result(&request)),
    };
    let server_bytes =
        encode_symbol_server_frame(&server_frame, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("definition result frame");
    assert_eq!(
        read_symbol_server_frame(
            &mut Cursor::new(server_bytes),
            DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES,
        )
        .expect("decode definition result"),
        Some(server_frame)
    );
}

#[test]
fn usage_at_position_request_and_terminal_result_round_trip_as_framed_json() {
    let request = usage_request();
    let client_frame = SymbolServerClientFrame::usage_at_position(request.clone());
    let client_bytes =
        encode_symbol_server_client_frame(&client_frame, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("usage-at-position request frame");
    assert_eq!(
        read_symbol_server_client_frame(
            &mut Cursor::new(client_bytes),
            DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES,
        )
        .expect("decode usage-at-position request"),
        Some(client_frame)
    );

    let server_frame = SymbolServerFrame::UsageAtPositionResult {
        schema: SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA.to_owned(),
        result: Box::new(usage_result(&request)),
    };
    let server_bytes =
        encode_symbol_server_frame(&server_frame, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("usage-at-position result frame");
    assert_eq!(
        read_symbol_server_frame(
            &mut Cursor::new(server_bytes),
            DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES,
        )
        .expect("decode usage-at-position result"),
        Some(server_frame)
    );
}

#[test]
fn java_interaction_map_request_and_terminal_result_round_trip_as_framed_json() {
    let request = interaction_map_request();
    let client_frame = SymbolServerClientFrame::java_interaction_map(request.clone());
    let client_bytes =
        encode_symbol_server_client_frame(&client_frame, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("Java interaction-map request frame");
    assert_eq!(
        read_symbol_server_client_frame(
            &mut Cursor::new(client_bytes),
            DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES,
        )
        .expect("decode Java interaction-map request"),
        Some(client_frame)
    );

    let server_frame = SymbolServerFrame::JavaInteractionMapResult {
        schema: SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA.to_owned(),
        result: Box::new(JavaInteractionMapResult::invalid_request(
            &request,
            "fixture interaction-map result",
        )),
    };
    let server_bytes =
        encode_symbol_server_frame(&server_frame, DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES)
            .expect("Java interaction-map result frame");
    assert_eq!(
        &server_bytes[..4],
        &u32::try_from(server_bytes.len() - 4).unwrap().to_le_bytes()
    );
    assert!(server_bytes.len() <= DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES);
    assert_eq!(
        read_symbol_server_frame(
            &mut Cursor::new(server_bytes),
            DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES,
        )
        .expect("decode Java interaction-map result"),
        Some(server_frame)
    );
}

#[test]
fn oversized_frame_is_rejected_from_header_before_payload_allocation() {
    let maximum = 32;
    let mut reader = Cursor::new(33_u32.to_le_bytes());
    assert!(matches!(
        read_symbol_server_client_frame(&mut reader, maximum),
        Err(SymbolServerProtocolError::FrameTooLarge {
            length: 33,
            maximum: 32
        })
    ));
}

#[test]
fn clean_eof_and_truncation_are_distinct() {
    assert!(
        read_symbol_server_client_frame(&mut Cursor::new(Vec::new()), 128)
            .expect("clean EOF")
            .is_none()
    );
    assert!(matches!(
        read_symbol_server_client_frame(&mut Cursor::new(vec![1, 2]), 128),
        Err(SymbolServerProtocolError::TruncatedHeader { received: 2 })
    ));

    let mut truncated_payload = Vec::from(4_u32.to_le_bytes());
    truncated_payload.extend_from_slice(b"{}");
    assert!(matches!(
        read_symbol_server_client_frame(&mut Cursor::new(truncated_payload), 128),
        Err(SymbolServerProtocolError::TruncatedPayload {
            expected: 4,
            received: 2
        })
    ));
}

#[test]
fn malformed_json_and_wrong_kind_schema_are_typed_errors() {
    let mut malformed = Vec::from(1_u32.to_le_bytes());
    malformed.push(b'{');
    assert!(matches!(
        read_symbol_server_client_frame(&mut Cursor::new(malformed), 128),
        Err(SymbolServerProtocolError::Decode(_))
    ));

    let mut frame = SymbolServerClientFrame::ping(1);
    if let SymbolServerClientFrame::Ping { schema, .. } = &mut frame {
        *schema = SYMBOL_SERVER_CANCEL_SCHEMA.to_owned();
    }
    assert!(matches!(
        frame.validate_schema(),
        Err(SymbolServerProtocolError::SchemaMismatch { .. })
    ));
}
