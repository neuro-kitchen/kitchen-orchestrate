//! Polars-powered Data Ops runnable as first-class nodes inside `kitchen-orchestrate` chains:
//! `merge_parquet`, `join_metadata`, `drop_nulls`, `fill_null_median`, `filter`, and versioned
//! `export_json`.
//!
//! `polars` is strictly isolated to this crate per `kitchen.toml`.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use orchestrate_model::{DataOpStep, FileRecord};
use polars::prelude::*;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DataOpsError {
    #[error("Polars error: {0}")]
    Polars(#[from] PolarsError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Message(String),
}

pub type DataOpsResult<T> = Result<T, DataOpsError>;

/// Summary returned after running a DataOps node in a chain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataOpsOutcome {
    pub merged_parquet: PathBuf,
    pub exported_json: Option<PathBuf>,
    pub input_files: usize,
    pub rows_out: usize,
    pub cols_out: usize,
    pub chain_version: String,
}

/// Runs a sequence of [`DataOpStep`]s over Parquet/CSV files in `input_dir`, writing the merged
/// Parquet table and optional versioned JSON summary into `output_dir`.
pub fn run_data_ops(
    input_dir: &Path,
    output_dir: &Path,
    chain_version: &str,
    catalog_files: &[FileRecord],
    steps: &[DataOpStep],
) -> DataOpsResult<DataOpsOutcome> {
    fs::create_dir_all(output_dir)?;

    let mut frames: Vec<DataFrame> = Vec::new();
    let mut input_files = 0usize;

    for entry in fs::read_dir(input_dir)?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let mut df = if ext == "parquet" {
            ParquetReader::new(File::open(&path)?).finish()?
        } else if ext == "csv" {
            CsvReadOptions::default()
                .try_into_reader_with_file_path(Some(path.clone()))?
                .finish()?
        } else {
            continue;
        };
        let n = df.height();
        let source_col = Column::new("file_name".into(), vec![file_name; n]);
        let _ = df.with_column(source_col);
        frames.push(df);
        input_files += 1;
    }

    let mut df = if frames.is_empty() {
        // Synthesize a minimal table from catalog metadata when no tabular files are present yet
        let names: Vec<String> = catalog_files.iter().map(|f| f.file_name.clone()).collect();
        let subjects: Vec<String> = catalog_files.iter().map(|f| f.subject.clone()).collect();
        let genotypes: Vec<String> = catalog_files.iter().map(|f| f.genotype.clone()).collect();
        let sizes: Vec<u64> = catalog_files.iter().map(|f| f.size_bytes).collect();
        let h = names.len();
        DataFrame::new(
            h,
            vec![
                Column::new("file_name".into(), names),
                Column::new("subject".into(), subjects),
                Column::new("genotype".into(), genotypes),
                Column::new("size_bytes".into(), sizes),
            ],
        )?
    } else {
        let mut acc = frames.remove(0);
        for next in frames {
            acc = acc.vstack(&next)?;
        }
        acc
    };

    let mut exported_json = None;

    for step in steps {
        match step {
            DataOpStep::MergeParquet { .. } => {
                // Already merged across input_dir above
            }
            DataOpStep::JoinMetadata { columns, .. } => {
                let file_names: Option<Vec<String>> = df.column("file_name").ok().map(|fn_col| {
                    let s = fn_col.as_materialized_series();
                    (0..df.height())
                        .map(|i| match s.get(i) {
                            Ok(AnyValue::String(st)) => st.to_string(),
                            Ok(AnyValue::StringOwned(st)) => st.to_string(),
                            _ => String::new(),
                        })
                        .collect()
                });
                if let Some(fnames) = file_names {
                    for meta_col in columns {
                        if df.column(meta_col).is_ok() {
                            continue;
                        }
                        let vals: Vec<String> = fnames
                            .iter()
                            .map(|fname| {
                                let found = catalog_files.iter().find(|f| &f.file_name == fname);
                                match (meta_col.as_str(), found) {
                                    ("subject", Some(f)) => f.subject.clone(),
                                    ("genotype", Some(f)) => f.genotype.clone(),
                                    ("session", Some(f)) => f.session.clone(),
                                    _ => String::new(),
                                }
                            })
                            .collect();
                        df.with_column(Column::new(meta_col.as_str().into(), vals))?;
                    }
                }
            }
            DataOpStep::DropNulls { columns } => {
                let subset: Option<Vec<String>> = (!columns.is_empty()).then(|| columns.clone());
                df = df.drop_nulls(subset.as_deref())?;
            }
            DataOpStep::FillNullMedian { columns } => {
                let target_cols: Vec<String> = if columns.is_empty() {
                    df.columns()
                        .iter()
                        .filter(|c| c.dtype().is_primitive_numeric())
                        .map(|c| c.name().to_string())
                        .collect()
                } else {
                    columns.clone()
                };
                for col_name in target_cols {
                    let Ok(col) = df.column(&col_name) else { continue };
                    if !col.dtype().is_primitive_numeric() {
                        continue;
                    }
                    let f64_col = col.cast(&DataType::Float64)?;
                    let ca = f64_col.f64()?;
                    let mut valid: Vec<f64> = ca.iter().flatten().filter(|v| v.is_finite()).collect();
                    if valid.is_empty() {
                        continue;
                    }
                    valid.sort_by(|a, b| a.total_cmp(b));
                    let med = valid[valid.len() / 2];
                    let filled: Vec<f64> = ca
                        .iter()
                        .map(|opt| match opt {
                            Some(v) if v.is_finite() => v,
                            _ => med,
                        })
                        .collect();
                    df.with_column(Column::new(col_name.into(), filled))?;
                }
            }
            DataOpStep::Filter { column, cmp, value } => {
                if let Ok(col) = df.column(column) {
                    let s = col.as_materialized_series();
                    let n = df.height();
                    let mut keep = Vec::with_capacity(n);
                    for i in 0..n {
                        let av = s.get(i).unwrap_or(AnyValue::Null);
                        let lhs = match av {
                            AnyValue::String(st) => st.to_string(),
                            AnyValue::StringOwned(st) => st.to_string(),
                            other => other.to_string(),
                        };
                        let ok = match cmp.as_str() {
                            "!=" => lhs != *value,
                            "==" => lhs == *value,
                            _ => true,
                        };
                        keep.push(ok);
                    }
                    let mask = BooleanChunked::new(PlSmallStr::from_static("filter"), keep);
                    df = df.filter(&mask)?;
                }
            }
            DataOpStep::ExportJson { filename, include_lineage } => {
                let out_path = output_dir.join(filename);
                let payload = serde_json::json!({
                    "chain_version": chain_version,
                    "rows": df.height(),
                    "columns": df.get_column_names().iter().map(|c| c.to_string()).collect::<Vec<_>>(),
                    "input_files": input_files,
                    "include_lineage": include_lineage,
                });
                fs::write(&out_path, serde_json::to_string_pretty(&payload)?)?;
                exported_json = Some(out_path);
            }
        }
    }

    let merged_parquet = output_dir.join(format!("merged_cohort_{chain_version}.parquet"));
    let mut out_file = File::create(&merged_parquet)?;
    ParquetWriter::new(&mut out_file).finish(&mut df)?;

    Ok(DataOpsOutcome {
        merged_parquet,
        exported_json,
        input_files,
        rows_out: df.height(),
        cols_out: df.width(),
        chain_version: chain_version.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_parquet_and_exports_json() {
        let tmp = tempfile::tempdir().unwrap();
        let inp = tmp.path().join("in");
        let out = tmp.path().join("out");
        fs::create_dir_all(&inp).unwrap();

        for (name, val) in [("a.parquet", 10.0_f64), ("b.parquet", 20.0_f64)] {
            let mut df = DataFrame::new(1, vec![Column::new("cell_count".into(), vec![val])]).unwrap();
            let mut f = File::create(inp.join(name)).unwrap();
            ParquetWriter::new(&mut f).finish(&mut df).unwrap();
        }

        let res = run_data_ops(
            &inp,
            &out,
            "v1.0",
            &[],
            &[
                DataOpStep::MergeParquet { glob: "*.parquet".into() },
                DataOpStep::ExportJson { filename: "summary.json".into(), include_lineage: true },
            ],
        )
        .unwrap();
        assert_eq!(res.input_files, 2);
        assert_eq!(res.rows_out, 2);
        assert!(res.merged_parquet.exists());
        assert!(res.exported_json.unwrap().exists());
    }
}
