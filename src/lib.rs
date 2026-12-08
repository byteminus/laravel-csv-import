//! Bounded request-size CSV parsing with row-level feedback.

#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::error::Error;
use std::fmt::{self, Display, Formatter};

use csv::{ReaderBuilder, StringRecord, Trim};
use serde::de::DeserializeOwned;

/// Application-defined limits on source bytes and data records.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub max_bytes: usize,
    /// Counts valid and invalid data records, excluding the header.
    pub max_rows: usize,
}

/// An input-wide failure. No partial report is returned.
#[derive(Debug, Eq, PartialEq)]
pub enum ImportError {
    TooManyBytes { limit: usize, actual: usize },
    TooManyRows { limit: usize },
    MissingHeader,
    InvalidHeader,
}

impl Display for ImportError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyBytes { limit, actual } => {
                write!(formatter, "CSV input has {actual} bytes, exceeding {limit}")
            }
            Self::TooManyRows { limit } => write!(formatter, "CSV exceeds {limit} data rows"),
            Self::MissingHeader => formatter.write_str("CSV header is missing"),
            Self::InvalidHeader => {
                formatter.write_str("CSV headers must be unique, nonempty UTF-8 values")
            }
        }
    }
}

impl Error for ImportError {}

/// A data record that failed parsing or deserialization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowError {
    /// One-based data record index, excluding the header.
    pub row: usize,
    /// One-based physical line where the record starts.
    pub line: u64,
    pub kind: RowErrorKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowErrorKind {
    InvalidRecord,
    InvalidValue,
}

/// Successful records and diagnostics in their original relative order.
#[derive(Debug, Eq, PartialEq)]
pub struct ImportReport<T> {
    pub rows: Vec<T>,
    pub errors: Vec<RowError>,
}

/// Parses UTF-8, comma-delimited CSV into a Serde struct using the header
/// names. Header names are trimmed and cell values are preserved. Invalid data
/// records are reported while processing continues to later records.
pub fn import_csv<T: DeserializeOwned>(
    bytes: &[u8],
    limits: Limits,
) -> Result<ImportReport<T>, ImportError> {
    if bytes.len() > limits.max_bytes {
        return Err(ImportError::TooManyBytes {
            limit: limits.max_bytes,
            actual: bytes.len(),
        });
    }

    let mut reader = ReaderBuilder::new().trim(Trim::Headers).from_reader(bytes);
    let headers = reader
        .headers()
        .map_err(|_| ImportError::InvalidHeader)?
        .clone();
    if headers.is_empty() {
        return Err(ImportError::MissingHeader);
    }

    let mut seen = HashSet::new();
    if headers
        .iter()
        .any(|header| header.is_empty() || !seen.insert(header))
    {
        return Err(ImportError::InvalidHeader);
    }

    let mut report = ImportReport {
        rows: Vec::new(),
        errors: Vec::new(),
    };

    let mut record = StringRecord::new();
    let mut row = 0;
    loop {
        let result = reader.read_record(&mut record);
        if matches!(result, Ok(false)) {
            return Ok(report);
        }
        if row == limits.max_rows {
            return Err(ImportError::TooManyRows {
                limit: limits.max_rows,
            });
        }

        row += 1;
        let (kind, position) = match result {
            Ok(_) => match record.deserialize(Some(&headers)) {
                Ok(value) => {
                    report.rows.push(value);
                    continue;
                }
                Err(_) => (RowErrorKind::InvalidValue, record.position().cloned()),
            },
            Err(error) => (RowErrorKind::InvalidRecord, error.position().cloned()),
        };

        let line = position.as_ref().map_or_else(
            || reader.position().line(),
            csv::Position::line,
        );
        report.errors.push(RowError { row, line, kind });
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Deserialize, Eq, PartialEq)]
    struct Item {
        sku: String,
        quantity: u32,
    }

    const LIMITS: Limits = Limits {
        max_bytes: 128,
        max_rows: 20,
    };

    #[test]
    fn maps_typed_values_using_trimmed_headers_in_any_order() {
        let report = import_csv::<Item>(b" quantity , sku\r\n2, A-1 \r\n", LIMITS).unwrap();
        assert_eq!(
            report.rows,
            [Item {
                sku: " A-1 ".into(),
                quantity: 2,
            }]
        );
        assert!(report.errors.is_empty());
    }

    #[test]
    fn reports_invalid_rows_and_keeps_following_rows() {
        let input = b"sku,quantity\n\"multi\nline\",2\nB,invalid\nmissing\nD,4\n";
        let report = import_csv::<Item>(input, LIMITS).unwrap();
        assert_eq!(report.rows.len(), 2);
        assert_eq!(report.rows[1].sku, "D");
        assert_eq!(
            report.errors,
            [
                RowError {
                    row: 2,
                    line: 4,
                    kind: RowErrorKind::InvalidValue
                },
                RowError {
                    row: 3,
                    line: 5,
                    kind: RowErrorKind::InvalidRecord
                }
            ]
        );
    }

    #[test]
    fn rejects_ambiguous_and_missing_headers() {
        assert_eq!(
            import_csv::<Item>(b"sku, sku \nA,1\n", LIMITS),
            Err(ImportError::InvalidHeader)
        );
        assert_eq!(
            import_csv::<Item>(b"\n", LIMITS),
            Err(ImportError::MissingHeader)
        );
    }

    #[test]
    fn enforces_byte_and_record_limits() {
        let input = b"sku,quantity\nA,broken\nB,2\n";
        let mut limits = Limits {
            max_bytes: input.len() - 1,
            max_rows: 1,
        };
        assert_eq!(
            import_csv::<Item>(input, limits),
            Err(ImportError::TooManyBytes {
                limit: input.len() - 1,
                actual: input.len()
            })
        );
        limits.max_bytes = input.len();
        assert_eq!(
            import_csv::<Item>(input, limits),
            Err(ImportError::TooManyRows { limit: 1 })
        );
        limits.max_rows = 2;
        assert!(import_csv::<Item>(input, limits).is_ok());
    }
}
