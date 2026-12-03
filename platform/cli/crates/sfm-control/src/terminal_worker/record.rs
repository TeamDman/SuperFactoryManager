use facet::Facet;

#[derive(Debug, Facet, PartialEq)]
#[repr(u8)]
#[facet(tag = "type", rename_all = "snake_case")]
pub(super) enum Record {
    Ready {
        version: u8,
        max_line_bytes: usize,
        max_commands: u32,
    },
    Ack {
        version: u8,
        id: u32,
        count: u32,
        u: f64,
        v: f64,
    },
    Render {
        version: u8,
        count: u32,
        color: String,
    },
    Bye {
        version: u8,
        count: u32,
        reason: String,
    },
    Error {
        version: u8,
        count: u32,
        code: String,
    },
}
