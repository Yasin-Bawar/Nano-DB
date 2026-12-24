//! Repair jobs.
//!
//! A customer walks in with a battery or a whole motorcycle that has stopped
//! working. The counter books it in with whatever is known about the machine
//! and writes down every complaint as a separate problem; the repair bench then
//! works through the list, ticking each one off, and closes the job so the shop
//! can tell the customer it is ready.
//!
//! One table serves both benches. `kind` says whether the job is a battery or a
//! motorcycle, and the pages are per kind, but a job is a job: the same list,
//! the same problem log, the same closing.

use nano_shared::Permission;
use rusqlite::types::Value as SqlValue;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{next_doc_no, normalize_fields, p, pick, row_param, IdParam, ListParams};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;
use crate::util::{like_pattern, normalize_text, today};
use crate::writer::Writer;

/// What the counter may set when booking a machine in. The number, the status
/// and the dates are decided here.
const FIELDS: &[&str] = &[
    "kind",
    "customer_id",
    "customer_name",
    "customer_phone",
    "mc_chassis_no",
    "mc_brand",
    "mc_model",
    "mc_color",
    "mc_motor_no",
    "bat_brand",
    "bat_model",
    "bat_serial",
    "bat_chemistry",
    "bat_voltage",
    "bat_capacity_ah",
    "bat_count",
    "notes",
];

/// What the repair bench reports back. Deliberately separate from `FIELDS`:
/// `repairs.fix` grants this much and no more, so a technician records the work
/// without being able to rewrite the complaint he was given.
const WORK_FIELDS: &[&str] = &["work_done", "charge", "technician"];

const UPPER_FIELDS: &[&str] = &["mc_chassis_no", "mc_motor_no", "bat_serial"];

const PROBLEM_FIELDS: &[&str] = &["title", "detail"];

const SELECT_SQL: &str = "
SELECT r.id, r.job_no, r.kind, r.customer_id, r.customer_name, r.customer_phone,
       r.mc_chassis_no, r.mc_brand, r.mc_model, r.mc_color, r.mc_motor_no,
       r.bat_brand, r.bat_model, r.bat_serial, r.bat_chemistry, r.bat_voltage,
       r.bat_capacity_ah, r.bat_count,
       r.received_date, r.status, r.work_done, r.charge, r.technician,
       r.fixed_date, r.delivered_date, r.notes,
       r.sync_state, r.created_at, r.updated_at,
       c.full_name AS customer_on_file, c.phone AS customer_on_file_phone,
       coalesce(c.full_name, r.customer_name) AS display_name,
       coalesce((SELECT count(*) FROM repair_problems pr
                 WHERE pr.job_id = r.id AND pr.deleted = 0), 0) AS problem_count,
       coalesce((SELECT count(*) FROM repair_problems pr
                 WHERE pr.job_id = r.id AND pr.deleted = 0 AND pr.is_fixed = 1), 0) AS problem_fixed
FROM repair_jobs r
LEFT JOIN customers c ON c.id = r.customer_id";

fn trimmed(o: &Option<String>) -> Option<String> {
    o.as_deref().map(normalize_text).filter(|s| !s.is_empty())
}

fn upper_identifiers(m: &mut Map<String, Value>) {
    for f in UPPER_FIELDS {
        if let Some(Value::String(s)) = m.get(*f) {
            let up = s.to_uppercase();
            m.insert((*f).into(), json!(up));
        }
    }
}

// ------------------------------------------------------------------- list ---

#[derive(Deserialize)]
struct Filters {
    #[serde(flatten)]
    list: ListParams,
    /// `battery` or `motorcycle`. Each bench has its own page.
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    chassis_no: Option<String>,
    #[serde(default)]
    customer_id: Option<String>,
}

pub fn list(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::RepairsView)?;
    let f: Filters = p(params)?;
    let a = &f.list;

    let mut args: Vec<SqlValue> = Vec::new();
    let mut where_sql = String::from("r.deleted = 0");
    let next = |args: &mut Vec<SqlValue>, v: SqlValue| {
        args.push(v);
        args.len()
    };

    let q = a.q();
    if q != "%%" {
        let n = next(&mut args, q.into());
        where_sql.push_str(&format!(
            " AND (r.job_no LIKE ?{n} ESCAPE '\\' OR coalesce(r.customer_name,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(r.customer_phone,'') LIKE ?{n} ESCAPE '\\' OR coalesce(c.full_name,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(c.phone,'') LIKE ?{n} ESCAPE '\\' OR coalesce(r.mc_chassis_no,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(r.mc_motor_no,'') LIKE ?{n} ESCAPE '\\' OR coalesce(r.bat_serial,'') LIKE ?{n} ESCAPE '\\'
              OR coalesce(r.mc_brand,'') LIKE ?{n} ESCAPE '\\' OR coalesce(r.bat_brand,'') LIKE ?{n} ESCAPE '\\')"
        ));
    }
    if let Some(kind) = trimmed(&f.kind) {
        let n = next(&mut args, kind.into());
        where_sql.push_str(&format!(" AND r.kind = ?{n}"));
    }
    if let Some(v) = trimmed(&f.chassis_no) {
        let n = next(&mut args, like_pattern(&v).into());
        where_sql.push_str(&format!(" AND coalesce(r.mc_chassis_no,'') LIKE ?{n} ESCAPE '\\'"));
    }
    if let Some(id) = trimmed(&f.customer_id) {
        let n = next(&mut args, id.into());
        where_sql.push_str(&format!(" AND r.customer_id = ?{n}"));
    }
    match a.status.as_deref().filter(|s| !s.is_empty()) {
        // "Open" is the question the bench actually asks: what is still on it.
        Some("open") => where_sql.push_str(" AND r.status IN ('received', 'in_progress')"),
        Some(status) => {
            let n = next(&mut args, status.to_string().into());
            where_sql.push_str(&format!(" AND r.status = ?{n}"));
        }
        None => {}
    }
    {
        let from = next(&mut args, a.from().into());
        let to = next(&mut args, a.to().into());
        where_sql.push_str(&format!(" AND r.received_date BETWEEN ?{from} AND ?{to}"));
    }

    let limit = next(&mut args, a.limit().into());
    let offset = next(&mut args, a.offset().into());
    let sql = format!(
        "{SELECT_SQL} WHERE {where_sql} ORDER BY r.received_date DESC, r.created_at DESC LIMIT ?{limit} OFFSET ?{offset}"
    );
    let rows = db::query_json(conn, &sql, &args, None)?;
    let total = db::scalar_i64(
        conn,
        &format!("SELECT count(*) FROM repair_jobs r LEFT JOIN customers c ON c.id = r.customer_id WHERE {where_sql}"),
        &args[..args.len() - 2],
    )?;
    let open = rows.iter().filter(|r| matches!(r["status"].as_str(), Some("received" | "in_progress"))).count();
    Ok(json!({ "rows": rows, "total": total, "open": open }))
}

fn problems(conn: &Connection, job_id: &str) -> ApiResult<Vec<Value>> {
    db::query_json(
        conn,
        "SELECT id, job_id, title, detail, is_fixed, fixed_date, fixed_note, created_at
         FROM repair_problems WHERE job_id = ?1 AND deleted = 0 ORDER BY created_at",
        &[job_id.to_string().into()],
        None,
    )
}

fn load(conn: &Connection, id: &str) -> ApiResult<Value> {
    db::query_one(conn, &format!("{SELECT_SQL} WHERE r.id = ?1 AND r.deleted = 0"), &[id.to_string().into()], None)?
        .ok_or_else(|| ApiError::not_found("پذیرش تعمیر پیدا نشد"))
}

pub fn get(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::RepairsView)?;
    let IdParam { id } = p(params)?;
    let job = load(conn, &id)?;
    let customer = match job["customer_id"].as_str() {
        Some(cid) if ctx.can(Permission::CustomersView) => db::query_one(
            conn,
            "SELECT * FROM customers WHERE id = ?1 AND deleted = 0",
            &[cid.to_string().into()],
            nano_shared::entity("customers"),
        )?
        .unwrap_or(Value::Null),
        _ => Value::Null,
    };
    Ok(json!({ "job": job, "problems": problems(conn, &id)?, "customer": customer }))
}

// ---------------------------------------------------------------- booking ---

#[derive(Deserialize)]
struct SaveInput {
    #[serde(default)]
    problems: Option<Vec<Map<String, Value>>>,
}

/// Book a machine in, or correct the details of one already booked.
///
/// The complaints travel with the job so the whole intake lands in one sync
/// group: a job without its problem list would be half a record.
pub fn save(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::RepairsEdit)?;
    let input = row_param(&params)?;
    let extra: SaveInput = p(params.clone())?;

    let mut m = pick(&input, FIELDS);
    normalize_fields(&mut m, &[]);
    upper_identifiers(&mut m);

    // A customer picked from the file carries his own name and number; the free
    // text is only for someone the shop has never written down.
    if m.get("customer_id").is_some_and(|v| !v.is_null()) {
        m.insert("customer_name".into(), Value::Null);
        m.insert("customer_phone".into(), Value::Null);
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);

    let job = match input.get("id").and_then(Value::as_str) {
        Some(id) => {
            let r = w.update("repair_jobs", id, m)?;
            w.audit("repairs.updated", "repair_jobs", id, json!({ "job_no": r["job_no"] }))?;
            r
        }
        None => {
            if let Some(cid) = m.get("customer_id").and_then(Value::as_str) {
                if db::get_row(&tx, "customers", cid)?.is_none() {
                    return Err(ApiError::validation("customer_id", "مشتری پیدا نشد"));
                }
            }
            m.insert("job_no".into(), json!(next_doc_no(&tx, "REP")?));
            m.insert("received_date".into(), json!(today()));
            m.insert("status".into(), json!("received"));
            let r = w.create("repair_jobs", m)?;
            w.audit(
                "repairs.created",
                "repair_jobs",
                r["id"].as_str().unwrap_or_default(),
                json!({ "job_no": r["job_no"], "kind": r["kind"] }),
            )?;
            r
        }
    };
    let job_id = job["id"].as_str().unwrap_or_default().to_string();

    for problem in extra.problems.unwrap_or_default() {
        let mut pm = pick(&problem, PROBLEM_FIELDS);
        normalize_fields(&mut pm, &[]);
        if pm.get("title").and_then(Value::as_str).map(str::trim).is_none_or(str::is_empty) {
            continue;
        }
        pm.insert("job_id".into(), json!(job_id));
        pm.insert("is_fixed".into(), json!(false));
        w.create("repair_problems", pm)?;
    }

    tx.commit()?;
    get(conn, ctx, json!({ "id": job_id }))
}

pub fn add_problem(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::RepairsEdit)?;
    #[derive(Deserialize)]
    struct Input {
        job_id: String,
        title: String,
        #[serde(default)]
        detail: Option<String>,
    }
    let a: Input = p(params)?;
    if db::get_row(conn, "repair_jobs", &a.job_id)?.is_none() {
        return Err(ApiError::not_found("پذیرش تعمیر پیدا نشد"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("job_id".into(), json!(a.job_id));
    m.insert("title".into(), json!(normalize_text(&a.title)));
    m.insert("detail".into(), json!(a.detail.as_deref().map(crate::util::normalize_chars).filter(|s| !s.is_empty())));
    m.insert("is_fixed".into(), json!(false));
    w.create("repair_problems", m)?;
    w.audit("repairs.problem_added", "repair_jobs", &a.job_id, json!({ "title": a.title }))?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": a.job_id }))
}

pub fn delete_problem(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::RepairsEdit)?;
    let IdParam { id } = p(params)?;
    let row = db::get_row(conn, "repair_problems", &id)?.ok_or_else(|| ApiError::not_found("مشکل پیدا نشد"))?;
    let job_id = row.get("job_id").and_then(Value::as_str).unwrap_or_default().to_string();
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.soft_delete("repair_problems", &id)?;
    w.audit("repairs.problem_deleted", "repair_jobs", &job_id, json!({}))?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": job_id }))
}

// ----------------------------------------------------------- the workbench --

/// Tick one complaint off, or put it back on the list.
pub fn set_problem_fixed(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::RepairsFix)?;
    #[derive(Deserialize)]
    struct Input {
        id: String,
        #[serde(default = "yes")]
        is_fixed: bool,
        #[serde(default)]
        fixed_note: Option<String>,
    }
    let a: Input = p(params)?;
    let row = db::get_row(conn, "repair_problems", &a.id)?.ok_or_else(|| ApiError::not_found("مشکل پیدا نشد"))?;
    let job_id = row.get("job_id").and_then(Value::as_str).unwrap_or_default().to_string();

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    let mut m = Map::new();
    m.insert("is_fixed".into(), json!(a.is_fixed));
    m.insert("fixed_date".into(), if a.is_fixed { json!(today()) } else { Value::Null });
    m.insert(
        "fixed_note".into(),
        json!(a.fixed_note.as_deref().map(crate::util::normalize_chars).filter(|s| !s.is_empty())),
    );
    w.update("repair_problems", &a.id, m)?;
    w.audit(
        if a.is_fixed { "repairs.problem_fixed" } else { "repairs.problem_reopened" },
        "repair_jobs",
        &job_id,
        json!({ "title": row.get("title") }),
    )?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": job_id }))
}

fn yes() -> bool {
    true
}

/// Move the job along: start work, close it, or hand the machine back.
pub fn set_status(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    #[derive(Deserialize)]
    struct Input {
        id: String,
        status: String,
        #[serde(flatten)]
        work: Map<String, Value>,
    }
    let a: Input = p(params)?;
    if !nano_shared::models::REPAIR_STATUSES.contains(&a.status.as_str()) {
        return Err(ApiError::validation("status", "وضعیت معتبر نیست"));
    }
    // Handing the machine back is the shop's business; the bench reports on the
    // work. Everything else only needs `repairs.fix`.
    if a.status == "delivered" {
        ctx.require(Permission::RepairsEdit)?;
    } else {
        ctx.require(Permission::RepairsFix)?;
    }

    let job = db::get_row(conn, "repair_jobs", &a.id)?.ok_or_else(|| ApiError::not_found("پذیرش تعمیر پیدا نشد"))?;
    if job.get("status").and_then(Value::as_str) == Some("delivered") {
        return Err(ApiError::business("این موتر تحویل داده شده و تغییر نمی‌کند"));
    }

    let mut m = pick(&a.work, WORK_FIELDS);
    normalize_fields(&mut m, &[]);
    m.insert("status".into(), json!(a.status));
    match a.status.as_str() {
        "fixed" | "delivered" => {
            // Keep the day it was mended if it already carries one.
            if job.get("fixed_date").is_none_or(Value::is_null) {
                m.insert("fixed_date".into(), json!(today()));
            }
            if a.status == "delivered" {
                m.insert("delivered_date".into(), json!(today()));
            }
        }
        // Reopening clears the closing date, or the row would claim to be both.
        "received" | "in_progress" => {
            m.insert("fixed_date".into(), Value::Null);
        }
        _ => {}
    }

    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    w.update("repair_jobs", &a.id, m)?;
    w.audit("repairs.status_changed", "repair_jobs", &a.id, json!({ "status": a.status }))?;
    tx.commit()?;
    get(conn, ctx, json!({ "id": a.id }))
}

pub fn delete(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::RepairsEdit)?;
    let IdParam { id } = p(params)?;
    if db::get_row(conn, "repair_jobs", &id)?.is_none() {
        return Err(ApiError::not_found("پذیرش تعمیر پیدا نشد"));
    }
    let tx = conn.unchecked_transaction()?;
    let w = Writer::new(&tx, ctx);
    for problem in problems(&tx, &id)? {
        if let Some(pid) = problem["id"].as_str() {
            w.soft_delete("repair_problems", pid)?;
        }
    }
    w.soft_delete("repair_jobs", &id)?;
    w.audit("repairs.deleted", "repair_jobs", &id, json!({}))?;
    tx.commit()?;
    Ok(json!({ "ok": true }))
}
