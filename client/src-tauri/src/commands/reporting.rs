use std::sync::Arc;

use common::request::WebErrorReport;
use tauri::State;

use crate::reporting::{ErrorReport, Report, ReportHub};

#[tauri::command]
pub(crate) async fn report_web_error(
    report: WebErrorReport,
    hub: State<'_, Arc<ReportHub>>,
) -> Result<(), String> {
    hub.report(Report::Error(ErrorReport::web(report)));
    Ok(())
}
