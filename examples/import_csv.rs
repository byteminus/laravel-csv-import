use laravel_csv_import::{import_csv, Limits};
use serde::Deserialize;

#[derive(Deserialize)]
struct InventoryRow {
    sku: String,
    quantity: u32,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let report = import_csv::<InventoryRow>(
        b"sku,quantity\nA-100,3\nB-200,bad\n",
        Limits {
            max_bytes: 1024,
            max_rows: 20,
        },
    )?;
    for row in report.rows {
        println!("{}: {}", row.sku, row.quantity);
    }
    for error in report.errors {
        println!("Row {}, line {}: {:?}", error.row, error.line, error.kind);
    }
    Ok(())
}
