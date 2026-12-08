# Laravel CSV Import

Parse an uploaded CSV into typed Rust records and identify invalid rows before
writing data. The parser bounds both input bytes and the number of data records.
It collects valid rows and reports invalid rows without exposing cell values in
its diagnostics.

## Install

```toml
[dependencies]
laravel-csv-import = { git = "https://github.com/byteminus/laravel-csv-import.git", tag = "v1.0.0" }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

## Laravel Rust

This endpoint previews a raw `text/csv` request and does not write to the
database.

```rust
use laravel::prelude::*;
use laravel::http::StatusCode;
use laravel_csv_import::{import_csv, ImportError, Limits};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct InventoryRow {
    sku: String,
    quantity: u32,
}

pub async fn preview_import(request: Request) -> Response {
    let Some(payload) = request.content() else {
        return StatusCode::BAD_REQUEST.into_response();
    };

    let limits = Limits { max_bytes: 256 * 1024, max_rows: 2_000 };
    match import_csv::<InventoryRow>(payload.as_ref(), limits) {
        Ok(report) => {
            let errors: Vec<_> = report.errors.iter().map(|error| {
                json!({ "row": error.row, "line": error.line, "kind": format!("{:?}", error.kind) })
            }).collect();
            Json(json!({ "rows": report.rows, "errors": errors })).into_response()
        }
        Err(error @ ImportError::TooManyBytes { .. }) => {
            (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": error.to_string() }))).into_response()
        }
        Err(error) => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "error": error.to_string() }))).into_response()
        }
    }
}
```

Register `route.post("/imports/preview", preview_import);` under your application's
authorization middleware, and configure a matching upstream HTTP body limit
before reading request bytes. For multipart or disk-backed uploads, read only
up to your configured limit plus one byte before calling the importer.

This library accepts UTF-8 CSV with a header row. It checks duplicate and blank
header names, record length and record types. Field names and unknown-field
handling follow your Serde struct. Apply application-specific validation to
the successful rows before persistence. Review the report and use one database
transaction if your import requires all-or-nothing behavior.

```sh
cargo run --example import_csv
cargo test --all-targets
```

[MIT license](LICENSE). Independent community package.


See the package documentation for Laravel Rust integration. This release documents compatibility with the Laravel Rust 0.2 API.
