use chrono::{DateTime, Duration, Utc};
use jt_core::{sign_qr_payload, AppError, AppResult, TicketQrPayload};
use jt_db::begin_tenant_tx;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{normalize_bus_class, normalize_layout_type};

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct TicketDisplayOptions {
    #[serde(default = "default_true")]
    pub show_qr_code: bool,
    #[serde(default = "default_true")]
    pub show_seat_number: bool,
    #[serde(default = "default_true")]
    pub show_seat_tier: bool,
    #[serde(default = "default_true")]
    pub show_bus_plate: bool,
    #[serde(default = "default_true")]
    pub show_bus_class: bool,
    #[serde(default = "default_true")]
    pub show_layout_type: bool,
    #[serde(default = "default_true")]
    pub show_fare_breakdown: bool,
    #[serde(default = "default_true")]
    pub show_passenger_phone: bool,
    #[serde(default = "default_true")]
    pub show_boarding_bay: bool,
}

fn default_true() -> bool {
    true
}

impl Default for TicketDisplayOptions {
    fn default() -> Self {
        Self {
            show_qr_code: true,
            show_seat_number: true,
            show_seat_tier: true,
            show_bus_plate: true,
            show_bus_class: true,
            show_layout_type: true,
            show_fare_breakdown: true,
            show_passenger_phone: true,
            show_boarding_bay: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CustomTicketField {
    pub key: String,
    pub label: String,
    pub value: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertTicketTemplateRequest {
    pub name: String,
    pub description: Option<String>,
    pub bus_class: Option<String>,
    pub channel: Option<String>,
    pub layout_style: Option<String>, // MODERN_CARD, CLASSIC_BOARDING_PASS, THERMAL_80MM, COMPACT_MOBILE
    pub is_default: Option<bool>,
    pub is_active: Option<bool>,
    pub ticket_prefix: Option<String>,
    pub pnr_prefix: Option<String>,
    pub company_display_name: Option<String>,
    pub logo_url: Option<String>,
    pub primary_color: Option<String>,
    pub accent_color: Option<String>,
    pub header_text: Option<String>,
    pub subheader_text: Option<String>,
    pub boarding_instructions: Option<String>,
    pub luggage_policy: Option<String>,
    pub terms_and_conditions: Option<String>,
    pub footer_text: Option<String>,
    pub support_phone: Option<String>,
    pub support_email: Option<String>,
    pub website_url: Option<String>,
    pub display_options: Option<TicketDisplayOptions>,
    pub custom_fields: Option<Vec<CustomTicketField>>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TicketTemplateDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub bus_class: Option<String>,
    pub channel: Option<String>,
    pub layout_style: String,
    pub is_default: bool,
    pub is_active: bool,
    pub ticket_prefix: String,
    pub pnr_prefix: String,
    pub company_display_name: Option<String>,
    pub logo_url: Option<String>,
    pub primary_color: String,
    pub accent_color: String,
    pub header_text: Option<String>,
    pub subheader_text: Option<String>,
    pub boarding_instructions: Option<String>,
    pub luggage_policy: Option<String>,
    pub terms_and_conditions: Option<String>,
    pub footer_text: Option<String>,
    pub support_phone: Option<String>,
    pub support_email: Option<String>,
    pub website_url: Option<String>,
    pub display_options: serde_json::Value,
    pub custom_fields: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PreviewTicketTemplateRequest {
    pub passenger_name: Option<String>,
    pub route_name: Option<String>,
    pub origin_stop: Option<String>,
    pub destination_stop: Option<String>,
    pub seat_number: Option<String>,
    pub bus_class: Option<String>,
    pub layout_type: Option<String>,
    pub fare_minor: Option<i64>,
    pub currency: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertTicketTypeRequest {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub fare_multiplier: Option<f64>,
    pub discount_minor: Option<i64>,
    pub luggage_allowance_kg: Option<i32>,
    pub is_refundable: Option<bool>,
    pub is_reschedulable: Option<bool>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TicketTypeDto {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub fare_multiplier: f64,
    pub discount_minor: i64,
    pub luggage_allowance_kg: i32,
    pub is_refundable: bool,
    pub is_reschedulable: bool,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OpsBookingSummaryDto {
    pub booking_id: Uuid,
    pub pnr: String,
    pub trip_id: Uuid,
    pub route_name: String,
    pub bus_plate: String,
    pub bus_class: String,
    pub departure_at: DateTime<Utc>,
    pub from_stop_seq: i32,
    pub to_stop_seq: i32,
    pub status: String,
    pub channel: String,
    pub total_amount_minor: i64,
    pub currency: String,
    pub ticket_template_id: Option<Uuid>,
    pub tickets_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OpsTicketSummaryDto {
    pub ticket_id: Uuid,
    pub ticket_number: Option<String>,
    pub booking_id: Uuid,
    pub pnr: String,
    pub booking_status: String,
    pub channel: String,
    pub trip_id: Uuid,
    pub route_name: String,
    pub departure_at: DateTime<Utc>,
    pub bus_plate: String,
    pub bus_class: String,
    pub layout_type: String,
    pub seat_id: Uuid,
    pub seat_number: String,
    pub seat_position: String,
    pub seat_tier: String,
    pub passenger_name: String,
    pub passenger_phone: Option<String>,
    pub from_stop_name: String,
    pub to_stop_name: String,
    pub fare_minor: i64,
    pub currency: String,
    pub boarding_status: String,
    pub ticket_template_id: Option<Uuid>,
    pub ticket_type_code: Option<String>,
    pub custom_data: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpsBookingDetailDto {
    pub summary: OpsBookingSummaryDto,
    pub notes: Option<String>,
    pub tickets: Vec<OpsTicketSummaryDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateOpsTicketRequest {
    pub passenger_name: Option<String>,
    pub passenger_phone: Option<String>,
    pub new_seat_id: Option<Uuid>,
    pub ticket_template_id: Option<Uuid>,
    pub custom_data: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RenderedTicketDto {
    pub ticket_id: Option<Uuid>,
    pub ticket_number: String,
    pub pnr: String,
    pub template_id: Option<Uuid>,
    pub template_name: String,
    pub layout_style: String,
    pub company_display_name: String,
    pub logo_url: Option<String>,
    pub primary_color: String,
    pub accent_color: String,
    pub header_text: Option<String>,
    pub subheader_text: Option<String>,
    pub passenger_name: String,
    pub passenger_phone: Option<String>,
    pub route_name: String,
    pub origin_stop: String,
    pub destination_stop: String,
    pub departure_at: DateTime<Utc>,
    pub bus_plate: String,
    pub bus_class: String,
    pub layout_type: String,
    pub seat_number: String,
    pub seat_position: String,
    pub seat_tier: String,
    pub ticket_type_name: Option<String>,
    pub fare_minor: i64,
    pub currency: String,
    pub boarding_status: String,
    pub qr_payload: String,
    pub qr_signature: String,
    pub boarding_instructions: Option<String>,
    pub luggage_policy: Option<String>,
    pub terms_and_conditions: Option<String>,
    pub footer_text: Option<String>,
    pub support_phone: Option<String>,
    pub support_email: Option<String>,
    pub website_url: Option<String>,
    pub display_options: serde_json::Value,
    pub custom_fields: serde_json::Value,
    pub custom_data: serde_json::Value,
    pub rendered_html: String,
}

fn normalize_layout_style(raw: Option<&str>) -> AppResult<String> {
    let up = raw.unwrap_or("MODERN_CARD").trim().to_uppercase();
    if matches!(
        up.as_str(),
        "MODERN_CARD" | "CLASSIC_BOARDING_PASS" | "THERMAL_80MM" | "COMPACT_MOBILE"
    ) {
        Ok(up)
    } else {
        Err(AppError::Validation(
            "layout_style must be one of MODERN_CARD, CLASSIC_BOARDING_PASS, THERMAL_80MM, COMPACT_MOBILE"
                .to_string(),
        ))
    }
}

fn normalize_channel(raw: Option<&str>) -> AppResult<Option<String>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => {
            let up = c.to_uppercase();
            if matches!(up.as_str(), "APP" | "WEB" | "TERMINAL_POS") {
                Ok(Some(up))
            } else {
                Err(AppError::Validation(
                    "channel must be one of APP, WEB, TERMINAL_POS".to_string(),
                ))
            }
        }
        None => Ok(None),
    }
}

fn normalize_prefix(raw: Option<&str>, fallback: &str) -> AppResult<String> {
    let val = raw.unwrap_or(fallback).trim().to_uppercase();
    if val.is_empty() || val.len() > 8 || !val.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(AppError::Validation(
            "Prefix must be 1..8 alphanumeric characters".to_string(),
        ));
    }
    Ok(val)
}

fn normalize_hex_color(raw: Option<&str>, fallback: &str) -> AppResult<String> {
    let val = raw.unwrap_or(fallback).trim();
    let hex = val.strip_prefix('#').unwrap_or(val);
    if !(hex.len() == 6 || hex.len() == 3) || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::Validation(
            "Color must be a valid hex code like #1E3A8A".to_string(),
        ));
    }
    Ok(format!("#{}", hex.to_uppercase()))
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn format_minor_amount(minor: i64, currency: &str) -> String {
    let whole = minor / 100;
    let cents = (minor % 100).abs();
    format!("{currency} {whole}.{cents:02}")
}

fn render_ticket_html(ticket: &RenderedTicketDto) -> String {
    let opts: TicketDisplayOptions =
        serde_json::from_value(ticket.display_options.clone()).unwrap_or_default();
    let primary = escape_html(&ticket.primary_color);
    let accent = escape_html(&ticket.accent_color);
    let company = escape_html(&ticket.company_display_name);
    let header = ticket
        .header_text
        .as_deref()
        .map(escape_html)
        .unwrap_or_else(|| "BOARDING PASS".to_string());
    let subheader_block = ticket
        .subheader_text
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!(r#"<div style="font-size:11px;opacity:0.8;">{}</div>"#, escape_html(s)))
        .unwrap_or_default();
    let fare_str = format_minor_amount(ticket.fare_minor, &ticket.currency);
    let max_width = if ticket.layout_style == "THERMAL_80MM" {
        "320px"
    } else if ticket.layout_style == "COMPACT_MOBILE" {
        "420px"
    } else {
        "680px"
    };

    let logo_block = ticket
        .logo_url
        .as_deref()
        .filter(|u| !u.trim().is_empty())
        .map(|url| {
            format!(
                r#"<img src="{}" alt="{company}" style="height:36px;object-fit:contain;margin-right:12px;" />"#,
                escape_html(url)
            )
        })
        .unwrap_or_default();

    let phone_line = if opts.show_passenger_phone {
        ticket
            .passenger_phone
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .map(|p| format!(r#"<div style="font-size:12px;color:#475569;">{}</div>"#, escape_html(p)))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let seat_block = if opts.show_seat_number {
        let mut seat_details = vec![escape_html(&ticket.seat_position)];
        if opts.show_seat_tier {
            seat_details.push(escape_html(&ticket.seat_tier));
        }
        format!(
            r#"<div><div style="font-size:11px;color:#64748b;">SEAT</div><div style="font-weight:600;">{} ({})</div></div>"#,
            escape_html(&ticket.seat_number),
            seat_details.join(" • ")
        )
    } else {
        String::new()
    };

    let mut coach_parts = Vec::new();
    if opts.show_bus_plate {
        coach_parts.push(escape_html(&ticket.bus_plate));
    }
    if opts.show_bus_class {
        coach_parts.push(escape_html(&ticket.bus_class));
    }
    if opts.show_layout_type {
        coach_parts.push(format!("({})", escape_html(&ticket.layout_type)));
    }
    let coach_block = if coach_parts.is_empty() {
        String::new()
    } else {
        format!(
            r#"<div><div style="font-size:11px;color:#64748b;">COACH</div><div>{}</div></div>"#,
            coach_parts.join(" • ")
        )
    };

    let fare_block = if opts.show_fare_breakdown {
        let type_badge = ticket
            .ticket_type_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|t| format!(" ({})", escape_html(t)))
            .unwrap_or_default();
        format!(
            r#"<div><span style="font-size:11px;color:#64748b;">TOTAL FARE{type_badge}:</span> <strong>{fare_str}</strong></div>"#
        )
    } else {
        "<div></div>".to_string()
    };

    let qr_block = if opts.show_qr_code {
        format!(
            r#"<div style="font-family:monospace;font-size:11px;background:#f8fafc;padding:6px 10px;border-radius:6px;border:1px solid #e2e8f0;">QR:{}</div>"#,
            escape_html(&ticket.qr_payload.chars().take(24).collect::<String>())
        )
    } else {
        String::new()
    };

    let mut extra_kv = String::new();
    if let Some(fields) = ticket.custom_fields.as_array() {
        for f in fields {
            if let (Some(label), Some(val)) = (
                f.get("label").and_then(|v| v.as_str()),
                f.get("value").and_then(|v| v.as_str()),
            ) {
                extra_kv.push_str(&format!(
                    "<div><span style=\"font-size:11px;color:#64748b;\">{}:</span> <span>{}</span></div>",
                    escape_html(label),
                    escape_html(val)
                ));
            }
        }
    }
    if let Some(obj) = ticket.custom_data.as_object() {
        for (k, v) in obj {
            let val_str = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            extra_kv.push_str(&format!(
                "<div><span style=\"font-size:11px;color:#64748b;\">{}:</span> <span>{}</span></div>",
                escape_html(k),
                escape_html(&val_str)
            ));
        }
    }
    let custom_block = if extra_kv.is_empty() {
        String::new()
    } else {
        format!(r#"<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;margin-top:10px;font-size:12px;">{extra_kv}</div>"#)
    };

    let instructions_block = ticket
        .boarding_instructions
        .as_deref()
        .map(|t| format!("<p><strong>Boarding:</strong> {}</p>", escape_html(t)))
        .unwrap_or_default();
    let luggage_block = ticket
        .luggage_policy
        .as_deref()
        .map(|t| format!("<p><strong>Luggage:</strong> {}</p>", escape_html(t)))
        .unwrap_or_default();
    let terms_block = ticket
        .terms_and_conditions
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .map(|t| format!("<p><strong>Terms:</strong> {}</p>", escape_html(t)))
        .unwrap_or_default();

    let contact_parts: Vec<String> = [
        ticket.support_phone.as_deref().map(|s| format!("Tel: {}", escape_html(s))),
        ticket.support_email.as_deref().map(escape_html),
        ticket.website_url.as_deref().map(escape_html),
    ]
    .into_iter()
    .flatten()
    .collect();
    let contact_block = if contact_parts.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="jt-contact">{}</div>"#, contact_parts.join(" • "))
    };
    let footer_block = ticket
        .footer_text
        .as_deref()
        .map(|t| format!("<div class=\"jt-footer\">{}</div>", escape_html(t)))
        .unwrap_or_default();

    format!(
        r#"<div class="jt-ticket jt-{style}" style="max-width:{max_width};border:1px solid #e2e8f0;border-radius:12px;overflow:hidden;font-family:system-ui,-apple-system,sans-serif;color:#0f172a;background:#ffffff;">
  <div style="background:{primary};color:#ffffff;padding:16px 20px;display:flex;justify-content:space-between;align-items:center;">
    <div style="display:flex;align-items:center;">{logo_block}<div><div style="font-size:18px;font-weight:700;">{company}</div><div style="font-size:12px;opacity:0.9;">{header}</div>{subheader_block}</div></div>
    <div style="text-align:right;"><div style="font-size:11px;opacity:0.85;">PNR / TICKET</div><div style="font-size:15px;font-weight:700;color:{accent};">{pnr} • {tno}</div></div>
  </div>
  <div style="padding:16px 20px;">
    <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;margin-bottom:12px;">
      <div><div style="font-size:11px;color:#64748b;">PASSENGER</div><div style="font-weight:600;">{pax}</div>{phone_line}</div>
      {seat_block}
      <div><div style="font-size:11px;color:#64748b;">FROM</div><div style="font-weight:600;">{orig}</div></div>
      <div><div style="font-size:11px;color:#64748b;">TO</div><div style="font-weight:600;">{dest}</div></div>
      {coach_block}
      <div><div style="font-size:11px;color:#64748b;">DEPARTURE</div><div>{dep}</div></div>
    </div>
    <div style="border-top:1px dashed #cbd5e1;padding-top:12px;display:flex;justify-content:space-between;align-items:center;">
      {fare_block}
      {qr_block}
    </div>
    {custom_block}
    <div style="margin-top:12px;font-size:12px;color:#475569;">{instructions_block}{luggage_block}{terms_block}</div>
  </div>
  <div style="background:#f8fafc;padding:10px 20px;font-size:11px;color:#64748b;border-top:1px solid #e2e8f0;">{footer_block}{contact_block}</div>
</div>"#,
        style = escape_html(&ticket.layout_style.to_lowercase()),
        pnr = escape_html(&ticket.pnr),
        tno = escape_html(&ticket.ticket_number),
        pax = escape_html(&ticket.passenger_name),
        orig = escape_html(&ticket.origin_stop),
        dest = escape_html(&ticket.destination_stop),
        dep = ticket.departure_at.format("%Y-%m-%d %H:%M UTC"),
    )
}

struct NormalizedTemplateInputs {
    bus_class: Option<String>,
    channel: Option<String>,
    layout_style: String,
    ticket_prefix: String,
    pnr_prefix: String,
    primary_color: String,
    accent_color: String,
}

fn normalize_template_inputs(req: &UpsertTicketTemplateRequest) -> AppResult<NormalizedTemplateInputs> {
    if req.name.trim().is_empty() {
        return Err(AppError::Validation("Template name is required".to_string()));
    }
    let bus_class = match req.bus_class.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => Some(normalize_bus_class(c)?),
        None => None,
    };
    Ok(NormalizedTemplateInputs {
        bus_class,
        channel: normalize_channel(req.channel.as_deref())?,
        layout_style: normalize_layout_style(req.layout_style.as_deref())?,
        ticket_prefix: normalize_prefix(req.ticket_prefix.as_deref(), "TK")?,
        pnr_prefix: normalize_prefix(req.pnr_prefix.as_deref(), "JT")?,
        primary_color: normalize_hex_color(req.primary_color.as_deref(), "#1E3A8A")?,
        accent_color: normalize_hex_color(req.accent_color.as_deref(), "#F59E0B")?,
    })
}

pub async fn create_ticket_template(
    pool: &PgPool,
    tenant_id: Uuid,
    req: UpsertTicketTemplateRequest,
) -> AppResult<TicketTemplateDto> {
    let norm = normalize_template_inputs(&req)?;
    let display_options = serde_json::to_value(req.display_options.unwrap_or_default())
        .map_err(|e| AppError::Internal(format!("Failed to serialize display_options: {e}")))?;
    let custom_fields = serde_json::to_value(req.custom_fields.unwrap_or_default())
        .map_err(|e| AppError::Internal(format!("Failed to serialize custom_fields: {e}")))?;
    let is_default = req.is_default.unwrap_or(false);
    let is_active = req.is_active.unwrap_or(true);

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    if is_default {
        sqlx::query("UPDATE ticket_templates SET is_default = FALSE WHERE tenant_id = $1")
            .bind(tenant_id)
            .execute(&mut *tx)
            .await?;
    }

    let tpl: TicketTemplateDto = sqlx::query_as(
        r#"
        INSERT INTO ticket_templates (
            tenant_id, name, description, bus_class, channel, layout_style,
            is_default, is_active, ticket_prefix, pnr_prefix,
            company_display_name, logo_url, primary_color, accent_color,
            header_text, subheader_text, boarding_instructions, luggage_policy,
            terms_and_conditions, footer_text, support_phone, support_email, website_url,
            display_options, custom_fields
        )
        VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8, $9, $10,
            $11, $12, $13, $14,
            $15, $16, $17, $18,
            $19, $20, $21, $22, $23,
            $24, $25
        )
        RETURNING *
        "#,
    )
    .bind(tenant_id)
    .bind(req.name.trim())
    .bind(&req.description)
    .bind(&norm.bus_class)
    .bind(&norm.channel)
    .bind(&norm.layout_style)
    .bind(is_default)
    .bind(is_active)
    .bind(&norm.ticket_prefix)
    .bind(&norm.pnr_prefix)
    .bind(&req.company_display_name)
    .bind(&req.logo_url)
    .bind(&norm.primary_color)
    .bind(&norm.accent_color)
    .bind(&req.header_text)
    .bind(&req.subheader_text)
    .bind(&req.boarding_instructions)
    .bind(&req.luggage_policy)
    .bind(&req.terms_and_conditions)
    .bind(&req.footer_text)
    .bind(&req.support_phone)
    .bind(&req.support_email)
    .bind(&req.website_url)
    .bind(display_options)
    .bind(custom_fields)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(tpl)
}

pub async fn list_ticket_templates(
    pool: &PgPool,
    tenant_id: Uuid,
) -> AppResult<Vec<TicketTemplateDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let rows: Vec<TicketTemplateDto> = sqlx::query_as(
        "SELECT * FROM ticket_templates ORDER BY is_default DESC, created_at DESC",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows)
}

pub async fn get_ticket_template(
    pool: &PgPool,
    tenant_id: Uuid,
    template_id: Uuid,
) -> AppResult<TicketTemplateDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let row: TicketTemplateDto = sqlx::query_as("SELECT * FROM ticket_templates WHERE id = $1")
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Ticket template not found".to_string()))?;
    tx.commit().await?;
    Ok(row)
}

pub async fn update_ticket_template(
    pool: &PgPool,
    tenant_id: Uuid,
    template_id: Uuid,
    req: UpsertTicketTemplateRequest,
) -> AppResult<TicketTemplateDto> {
    let norm = normalize_template_inputs(&req)?;
    let display_options = req
        .display_options
        .map(serde_json::to_value)
        .transpose()
        .map_err(|e| AppError::Internal(format!("Failed to serialize display_options: {e}")))?;
    let custom_fields = req
        .custom_fields
        .map(serde_json::to_value)
        .transpose()
        .map_err(|e| AppError::Internal(format!("Failed to serialize custom_fields: {e}")))?;

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    if req.is_default == Some(true) {
        sqlx::query("UPDATE ticket_templates SET is_default = FALSE WHERE tenant_id = $1 AND id <> $2")
            .bind(tenant_id)
            .bind(template_id)
            .execute(&mut *tx)
            .await?;
    }

    let tpl: TicketTemplateDto = sqlx::query_as(
        r#"
        UPDATE ticket_templates
        SET name = $2,
            description = $3,
            bus_class = $4,
            channel = $5,
            layout_style = $6,
            is_default = COALESCE($7, is_default),
            is_active = COALESCE($8, is_active),
            ticket_prefix = $9,
            pnr_prefix = $10,
            company_display_name = $11,
            logo_url = $12,
            primary_color = $13,
            accent_color = $14,
            header_text = $15,
            subheader_text = $16,
            boarding_instructions = $17,
            luggage_policy = $18,
            terms_and_conditions = $19,
            footer_text = $20,
            support_phone = $21,
            support_email = $22,
            website_url = $23,
            display_options = COALESCE($24, display_options),
            custom_fields = COALESCE($25, custom_fields),
            updated_at = NOW()
        WHERE id = $1
        RETURNING *
        "#,
    )
    .bind(template_id)
    .bind(req.name.trim())
    .bind(&req.description)
    .bind(&norm.bus_class)
    .bind(&norm.channel)
    .bind(&norm.layout_style)
    .bind(req.is_default)
    .bind(req.is_active)
    .bind(&norm.ticket_prefix)
    .bind(&norm.pnr_prefix)
    .bind(&req.company_display_name)
    .bind(&req.logo_url)
    .bind(&norm.primary_color)
    .bind(&norm.accent_color)
    .bind(&req.header_text)
    .bind(&req.subheader_text)
    .bind(&req.boarding_instructions)
    .bind(&req.luggage_policy)
    .bind(&req.terms_and_conditions)
    .bind(&req.footer_text)
    .bind(&req.support_phone)
    .bind(&req.support_email)
    .bind(&req.website_url)
    .bind(display_options)
    .bind(custom_fields)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Ticket template not found".to_string()))?;

    tx.commit().await?;
    Ok(tpl)
}

pub async fn delete_ticket_template(
    pool: &PgPool,
    tenant_id: Uuid,
    template_id: Uuid,
) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let res = sqlx::query("DELETE FROM ticket_templates WHERE id = $1")
        .bind(template_id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Ticket template not found".to_string()));
    }
    tx.commit().await?;
    Ok(())
}

pub async fn preview_ticket_template(
    pool: &PgPool,
    tenant_id: Uuid,
    template_id: Uuid,
    req: PreviewTicketTemplateRequest,
) -> AppResult<RenderedTicketDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let tpl: TicketTemplateDto = sqlx::query_as("SELECT * FROM ticket_templates WHERE id = $1")
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Ticket template not found".to_string()))?;

    let (tenant_name, default_currency): (String, String) = sqlx::query_as(
        r#"
        SELECT t.name, COALESCE(tc.currency, 'USD')
        FROM tenants t
        LEFT JOIN tenant_configs tc ON tc.tenant_id = t.id
        WHERE t.id = $1
        "#,
    )
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    let bus_class = match req.bus_class.as_deref() {
        Some(c) => normalize_bus_class(c)?,
        None => tpl.bus_class.clone().unwrap_or_else(|| "EXECUTIVE".to_string()),
    };
    let layout_type = match req.layout_type.as_deref() {
        Some(lt) => normalize_layout_type(lt)?,
        None => if bus_class == "EXECUTIVE" { "2+1" } else { "2+2" }.to_string(),
    };

    let mut dto = RenderedTicketDto {
        ticket_id: None,
        ticket_number: format!("{}-SAMPLE01", tpl.ticket_prefix),
        pnr: format!("{}-SAMPLE", tpl.pnr_prefix),
        template_id: Some(tpl.id),
        template_name: tpl.name,
        layout_style: tpl.layout_style,
        company_display_name: tpl.company_display_name.unwrap_or(tenant_name),
        logo_url: tpl.logo_url,
        primary_color: tpl.primary_color,
        accent_color: tpl.accent_color,
        header_text: tpl.header_text,
        subheader_text: tpl.subheader_text,
        passenger_name: req.passenger_name.unwrap_or_else(|| "Ama Mensah".to_string()),
        passenger_phone: Some("+233555000111".to_string()),
        route_name: req.route_name.unwrap_or_else(|| "Accra - Kumasi Express".to_string()),
        origin_stop: req.origin_stop.unwrap_or_else(|| "Accra Circle Terminal".to_string()),
        destination_stop: req.destination_stop.unwrap_or_else(|| "Kumasi Asafo Terminal".to_string()),
        departure_at: Utc::now() + Duration::hours(3),
        bus_plate: "GR-2026-X".to_string(),
        bus_class,
        layout_type,
        seat_number: req.seat_number.unwrap_or_else(|| "1C".to_string()),
        seat_position: "SINGLE".to_string(),
        seat_tier: "VIP".to_string(),
        ticket_type_name: Some("Standard Adult".to_string()),
        fare_minor: req.fare_minor.unwrap_or(15000),
        currency: req.currency.unwrap_or(default_currency),
        boarding_status: "ISSUED".to_string(),
        qr_payload: "PREVIEW_QR_PAYLOAD_SIGNED_ED25519".to_string(),
        qr_signature: "PREVIEW_SIGNATURE_HEX".to_string(),
        boarding_instructions: tpl.boarding_instructions,
        luggage_policy: tpl.luggage_policy,
        terms_and_conditions: tpl.terms_and_conditions,
        footer_text: tpl.footer_text,
        support_phone: tpl.support_phone,
        support_email: tpl.support_email,
        website_url: tpl.website_url,
        display_options: tpl.display_options,
        custom_fields: tpl.custom_fields,
        custom_data: serde_json::json!({}),
        rendered_html: String::new(),
    };
    dto.rendered_html = render_ticket_html(&dto);
    Ok(dto)
}

fn validate_ticket_type_inputs(
    req: &UpsertTicketTypeRequest,
) -> AppResult<(String, Decimal, i64, i32)> {
    let code = req.code.trim().to_uppercase();
    if code.is_empty() || req.name.trim().is_empty() {
        return Err(AppError::Validation("code and name are required".to_string()));
    }
    let mult_f64 = req.fare_multiplier.unwrap_or(1.0);
    if !mult_f64.is_finite() || mult_f64 < 0.0 {
        return Err(AppError::Validation(
            "fare_multiplier must be non-negative".to_string(),
        ));
    }
    let mult = Decimal::try_from(mult_f64)
        .map_err(|_| AppError::Validation("Invalid fare_multiplier".to_string()))?;
    let discount = req.discount_minor.unwrap_or(0);
    let luggage = req.luggage_allowance_kg.unwrap_or(20);
    if discount < 0 || luggage < 0 {
        return Err(AppError::Validation(
            "discount_minor and luggage_allowance_kg must be non-negative".to_string(),
        ));
    }
    Ok((code, mult, discount, luggage))
}

pub async fn create_ticket_type(
    pool: &PgPool,
    tenant_id: Uuid,
    req: UpsertTicketTypeRequest,
) -> AppResult<TicketTypeDto> {
    let (code, mult, discount, luggage) = validate_ticket_type_inputs(&req)?;

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let row: TicketTypeDto = sqlx::query_as(
        r#"
        INSERT INTO ticket_types (
            tenant_id, code, name, description, fare_multiplier, discount_minor,
            luggage_allowance_kg, is_refundable, is_reschedulable, is_active
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING id, tenant_id, code, name, description,
                  fare_multiplier::float8 AS fare_multiplier,
                  discount_minor, luggage_allowance_kg, is_refundable, is_reschedulable,
                  is_active, created_at, updated_at
        "#,
    )
    .bind(tenant_id)
    .bind(&code)
    .bind(req.name.trim())
    .bind(&req.description)
    .bind(mult)
    .bind(discount)
    .bind(luggage)
    .bind(req.is_refundable.unwrap_or(true))
    .bind(req.is_reschedulable.unwrap_or(true))
    .bind(req.is_active.unwrap_or(true))
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(row)
}

pub async fn list_ticket_types(pool: &PgPool, tenant_id: Uuid) -> AppResult<Vec<TicketTypeDto>> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let rows: Vec<TicketTypeDto> = sqlx::query_as(
        r#"
        SELECT id, tenant_id, code, name, description,
               fare_multiplier::float8 AS fare_multiplier,
               discount_minor, luggage_allowance_kg, is_refundable, is_reschedulable,
               is_active, created_at, updated_at
        FROM ticket_types
        ORDER BY created_at ASC
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows)
}

pub async fn update_ticket_type(
    pool: &PgPool,
    tenant_id: Uuid,
    type_id: Uuid,
    req: UpsertTicketTypeRequest,
) -> AppResult<TicketTypeDto> {
    let (code, mult, _, _) = validate_ticket_type_inputs(&req)?;
    if req.discount_minor.is_some_and(|d| d < 0) || req.luggage_allowance_kg.is_some_and(|l| l < 0) {
        return Err(AppError::Validation(
            "discount_minor and luggage_allowance_kg must be non-negative".to_string(),
        ));
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let row: TicketTypeDto = sqlx::query_as(
        r#"
        UPDATE ticket_types
        SET code = $2,
            name = $3,
            description = $4,
            fare_multiplier = $5,
            discount_minor = COALESCE($6, discount_minor),
            luggage_allowance_kg = COALESCE($7, luggage_allowance_kg),
            is_refundable = COALESCE($8, is_refundable),
            is_reschedulable = COALESCE($9, is_reschedulable),
            is_active = COALESCE($10, is_active),
            updated_at = NOW()
        WHERE id = $1
        RETURNING id, tenant_id, code, name, description,
                  fare_multiplier::float8 AS fare_multiplier,
                  discount_minor, luggage_allowance_kg, is_refundable, is_reschedulable,
                  is_active, created_at, updated_at
        "#,
    )
    .bind(type_id)
    .bind(&code)
    .bind(req.name.trim())
    .bind(&req.description)
    .bind(mult)
    .bind(req.discount_minor)
    .bind(req.luggage_allowance_kg)
    .bind(req.is_refundable)
    .bind(req.is_reschedulable)
    .bind(req.is_active)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Ticket type not found".to_string()))?;

    tx.commit().await?;
    Ok(row)
}

pub async fn delete_ticket_type(
    pool: &PgPool,
    tenant_id: Uuid,
    type_id: Uuid,
) -> AppResult<()> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let res = sqlx::query("DELETE FROM ticket_types WHERE id = $1")
        .bind(type_id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Ticket type not found".to_string()));
    }
    tx.commit().await?;
    Ok(())
}

pub async fn list_ops_bookings(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Option<Uuid>,
    pnr: Option<String>,
    status: Option<String>,
) -> AppResult<Vec<OpsBookingSummaryDto>> {
    let pnr_filter = pnr.map(|p| p.trim().to_uppercase()).filter(|p| !p.is_empty());
    let status_filter = status.map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty());

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let rows: Vec<OpsBookingSummaryDto> = sqlx::query_as(
        r#"
        SELECT b.id AS booking_id, b.pnr, b.trip_id, r.name AS route_name,
               bu.plate_number AS bus_plate, bu.bus_class, t.departure_at,
               b.from_stop_seq, b.to_stop_seq, b.status, b.channel,
               b.total_amount_minor, b.currency, b.ticket_template_id,
               COUNT(tk.id) AS tickets_count, b.created_at
        FROM bookings b
        JOIN trips t ON t.id = b.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses bu ON bu.id = t.bus_id
        LEFT JOIN tickets tk ON tk.booking_id = b.id
        WHERE ($1::uuid IS NULL OR b.trip_id = $1)
          AND ($2::text IS NULL OR UPPER(b.pnr) = $2)
          AND ($3::text IS NULL OR b.status = $3)
        GROUP BY b.id, r.name, bu.plate_number, bu.bus_class, t.departure_at
        ORDER BY b.created_at DESC
        LIMIT 200
        "#,
    )
    .bind(trip_id)
    .bind(pnr_filter)
    .bind(status_filter)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rows)
}

async fn fetch_ops_tickets_filtered(
    tx: &mut Transaction<'_, Postgres>,
    booking_id: Option<Uuid>,
    trip_id: Option<Uuid>,
    pnr: Option<&str>,
    boarding_status: Option<&str>,
) -> AppResult<Vec<OpsTicketSummaryDto>> {
    let rows: Vec<OpsTicketSummaryDto> = sqlx::query_as(
        r#"
        SELECT tk.id AS ticket_id, tk.ticket_number, tk.booking_id, b.pnr,
               b.status AS booking_status, b.channel, b.trip_id, r.name AS route_name,
               t.departure_at, bu.plate_number AS bus_plate, bu.bus_class,
               sl.layout_type, tk.seat_id, s.seat_number, s.seat_position, s.seat_tier,
               tk.passenger_name, tk.passenger_phone,
               s_from.name AS from_stop_name, s_to.name AS to_stop_name,
               tk.fare_minor, b.currency, tk.boarding_status,
               COALESCE(tk.ticket_template_id, b.ticket_template_id) AS ticket_template_id,
               tt.code AS ticket_type_code, tk.custom_data, tk.created_at
        FROM tickets tk
        JOIN bookings b ON b.id = tk.booking_id
        JOIN trips t ON t.id = b.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses bu ON bu.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = bu.layout_id
        JOIN seats s ON s.id = tk.seat_id
        JOIN trip_stops ts_from ON ts_from.trip_id = t.id AND ts_from.stop_sequence = b.from_stop_seq
        JOIN stops s_from ON s_from.id = ts_from.stop_id
        JOIN trip_stops ts_to ON ts_to.trip_id = t.id AND ts_to.stop_sequence = b.to_stop_seq
        JOIN stops s_to ON s_to.id = ts_to.stop_id
        LEFT JOIN ticket_types tt ON tt.id = tk.ticket_type_id
        WHERE ($1::uuid IS NULL OR tk.booking_id = $1)
          AND ($2::uuid IS NULL OR b.trip_id = $2)
          AND ($3::text IS NULL OR UPPER(b.pnr) = $3)
          AND ($4::text IS NULL OR tk.boarding_status = $4)
        ORDER BY tk.created_at DESC
        LIMIT 200
        "#,
    )
    .bind(booking_id)
    .bind(trip_id)
    .bind(pnr)
    .bind(boarding_status)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows)
}

pub async fn get_ops_booking_detail(
    pool: &PgPool,
    tenant_id: Uuid,
    booking_id: Uuid,
) -> AppResult<OpsBookingDetailDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let summary: OpsBookingSummaryDto = sqlx::query_as(
        r#"
        SELECT b.id AS booking_id, b.pnr, b.trip_id, r.name AS route_name,
               bu.plate_number AS bus_plate, bu.bus_class, t.departure_at,
               b.from_stop_seq, b.to_stop_seq, b.status, b.channel,
               b.total_amount_minor, b.currency, b.ticket_template_id,
               COUNT(tk.id) AS tickets_count, b.created_at
        FROM bookings b
        JOIN trips t ON t.id = b.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses bu ON bu.id = t.bus_id
        LEFT JOIN tickets tk ON tk.booking_id = b.id
        WHERE b.id = $1
        GROUP BY b.id, r.name, bu.plate_number, bu.bus_class, t.departure_at
        "#,
    )
    .bind(booking_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    let notes: Option<String> = sqlx::query_scalar("SELECT notes FROM bookings WHERE id = $1")
        .bind(booking_id)
        .fetch_one(&mut *tx)
        .await?;

    let tickets = fetch_ops_tickets_filtered(&mut tx, Some(booking_id), None, None, None).await?;
    tx.commit().await?;

    Ok(OpsBookingDetailDto {
        summary,
        notes,
        tickets,
    })
}

pub async fn list_ops_tickets(
    pool: &PgPool,
    tenant_id: Uuid,
    trip_id: Option<Uuid>,
    pnr: Option<String>,
    boarding_status: Option<String>,
) -> AppResult<Vec<OpsTicketSummaryDto>> {
    let pnr_filter = pnr.map(|p| p.trim().to_uppercase()).filter(|p| !p.is_empty());
    let status_filter = boarding_status
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let rows = fetch_ops_tickets_filtered(
        &mut tx,
        None,
        trip_id,
        pnr_filter.as_deref(),
        status_filter.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(rows)
}

/// Renders an issued ticket using either a requested template override, the ticket's stored
/// template, or the company's best-matching active template for `(bus_class, channel)`.
pub async fn render_ops_ticket(
    pool: &PgPool,
    tenant_id: Uuid,
    ticket_id: Uuid,
    template_id_override: Option<Uuid>,
) -> AppResult<RenderedTicketDto> {
    #[derive(FromRow)]
    struct TicketRenderRow {
        ticket_id: Uuid,
        ticket_number: Option<String>,
        pnr: String,
        channel: String,
        passenger_name: String,
        passenger_phone: Option<String>,
        route_name: String,
        origin_stop: String,
        destination_stop: String,
        departure_at: DateTime<Utc>,
        bus_plate: String,
        bus_class: String,
        layout_type: String,
        seat_number: String,
        seat_position: String,
        seat_tier: String,
        ticket_type_name: Option<String>,
        fare_minor: i64,
        currency: String,
        boarding_status: String,
        qr_payload: String,
        qr_signature: String,
        stored_template_id: Option<Uuid>,
        custom_data: serde_json::Value,
        tenant_name: String,
    }

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;
    let row: TicketRenderRow = sqlx::query_as(
        r#"
        SELECT tk.id AS ticket_id, tk.ticket_number, b.pnr, b.channel,
               tk.passenger_name, tk.passenger_phone, r.name AS route_name,
               s_from.name AS origin_stop, s_to.name AS destination_stop,
               t.departure_at, bu.plate_number AS bus_plate, bu.bus_class,
               sl.layout_type, s.seat_number, s.seat_position, s.seat_tier,
               tt.name AS ticket_type_name, tk.fare_minor, b.currency,
               tk.boarding_status, tk.qr_payload, tk.qr_signature,
               COALESCE(tk.ticket_template_id, b.ticket_template_id) AS stored_template_id,
               tk.custom_data, tn.name AS tenant_name
        FROM tickets tk
        JOIN bookings b ON b.id = tk.booking_id
        JOIN tenants tn ON tn.id = tk.tenant_id
        JOIN trips t ON t.id = b.trip_id
        JOIN routes r ON r.id = t.route_id
        JOIN buses bu ON bu.id = t.bus_id
        JOIN seat_layouts sl ON sl.id = bu.layout_id
        JOIN seats s ON s.id = tk.seat_id
        JOIN trip_stops ts_from ON ts_from.trip_id = t.id AND ts_from.stop_sequence = b.from_stop_seq
        JOIN stops s_from ON s_from.id = ts_from.stop_id
        JOIN trip_stops ts_to ON ts_to.trip_id = t.id AND ts_to.stop_sequence = b.to_stop_seq
        JOIN stops s_to ON s_to.id = ts_to.stop_id
        LEFT JOIN ticket_types tt ON tt.id = tk.ticket_type_id
        WHERE tk.id = $1
        "#,
    )
    .bind(ticket_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Ticket not found".to_string()))?;

    let target_tpl_id = template_id_override.or(row.stored_template_id);
    let tpl_opt: Option<TicketTemplateDto> = if let Some(tid) = target_tpl_id {
        let found: Option<TicketTemplateDto> =
            sqlx::query_as("SELECT * FROM ticket_templates WHERE id = $1")
                .bind(tid)
                .fetch_optional(&mut *tx)
                .await?;
        if found.is_none() && template_id_override.is_some() {
            return Err(AppError::NotFound("Ticket template not found".to_string()));
        }
        found
    } else {
        None
    };

    let resolved_tpl: Option<TicketTemplateDto> = match tpl_opt {
        Some(t) => Some(t),
        None => {
            sqlx::query_as(
                r#"
                SELECT *
                FROM ticket_templates
                WHERE is_active = TRUE
                  AND (bus_class IS NULL OR bus_class = $1)
                  AND (channel IS NULL OR channel = $2)
                ORDER BY
                    (CASE WHEN bus_class = $1 THEN 2 ELSE 0 END +
                     CASE WHEN channel = $2 THEN 1 ELSE 0 END) DESC,
                    is_default DESC,
                    created_at DESC
                LIMIT 1
                "#,
            )
            .bind(&row.bus_class)
            .bind(&row.channel)
            .fetch_optional(&mut *tx)
            .await?
        }
    };

    tx.commit().await?;

    let default_opts = serde_json::to_value(TicketDisplayOptions::default()).unwrap_or_default();
    let mut dto = match resolved_tpl {
        Some(tpl) => RenderedTicketDto {
            ticket_id: Some(row.ticket_id),
            ticket_number: row
                .ticket_number
                .unwrap_or_else(|| format!("{}-{}", tpl.ticket_prefix, row.ticket_id.to_string()[..8].to_uppercase())),
            pnr: row.pnr,
            template_id: Some(tpl.id),
            template_name: tpl.name,
            layout_style: tpl.layout_style,
            company_display_name: tpl.company_display_name.unwrap_or(row.tenant_name),
            logo_url: tpl.logo_url,
            primary_color: tpl.primary_color,
            accent_color: tpl.accent_color,
            header_text: tpl.header_text,
            subheader_text: tpl.subheader_text,
            passenger_name: row.passenger_name,
            passenger_phone: row.passenger_phone,
            route_name: row.route_name,
            origin_stop: row.origin_stop,
            destination_stop: row.destination_stop,
            departure_at: row.departure_at,
            bus_plate: row.bus_plate,
            bus_class: row.bus_class,
            layout_type: row.layout_type,
            seat_number: row.seat_number,
            seat_position: row.seat_position,
            seat_tier: row.seat_tier,
            ticket_type_name: row.ticket_type_name,
            fare_minor: row.fare_minor,
            currency: row.currency,
            boarding_status: row.boarding_status,
            qr_payload: row.qr_payload,
            qr_signature: row.qr_signature,
            boarding_instructions: tpl.boarding_instructions,
            luggage_policy: tpl.luggage_policy,
            terms_and_conditions: tpl.terms_and_conditions,
            footer_text: tpl.footer_text,
            support_phone: tpl.support_phone,
            support_email: tpl.support_email,
            website_url: tpl.website_url,
            display_options: tpl.display_options,
            custom_fields: tpl.custom_fields,
            custom_data: row.custom_data.clone(),
            rendered_html: String::new(),
        },
        None => RenderedTicketDto {
            ticket_id: Some(row.ticket_id),
            ticket_number: row
                .ticket_number
                .unwrap_or_else(|| format!("TK-{}", row.ticket_id.to_string()[..8].to_uppercase())),
            pnr: row.pnr,
            template_id: None,
            template_name: "Built-in Standard".to_string(),
            layout_style: "MODERN_CARD".to_string(),
            company_display_name: row.tenant_name,
            logo_url: None,
            primary_color: "#1E3A8A".to_string(),
            accent_color: "#F59E0B".to_string(),
            header_text: Some("INTERCITY BOARDING PASS".to_string()),
            subheader_text: None,
            passenger_name: row.passenger_name,
            passenger_phone: row.passenger_phone,
            route_name: row.route_name,
            origin_stop: row.origin_stop,
            destination_stop: row.destination_stop,
            departure_at: row.departure_at,
            bus_plate: row.bus_plate,
            bus_class: row.bus_class,
            layout_type: row.layout_type,
            seat_number: row.seat_number,
            seat_position: row.seat_position,
            seat_tier: row.seat_tier,
            ticket_type_name: row.ticket_type_name,
            fare_minor: row.fare_minor,
            currency: row.currency,
            boarding_status: row.boarding_status,
            qr_payload: row.qr_payload,
            qr_signature: row.qr_signature,
            boarding_instructions: None,
            luggage_policy: None,
            terms_and_conditions: None,
            footer_text: None,
            support_phone: None,
            support_email: None,
            website_url: None,
            display_options: default_opts,
            custom_fields: serde_json::json!([]),
            custom_data: row.custom_data,
            rendered_html: String::new(),
        },
    };
    dto.rendered_html = render_ticket_html(&dto);
    Ok(dto)
}

/// Allows Operations staff to modify passenger details, template assignment, or move a passenger
/// to another available seat on the same trip (atomically updating inventory & re-signing the QR).
pub async fn update_ops_ticket(
    pool: &PgPool,
    tenant_id: Uuid,
    ticket_id: Uuid,
    req: UpdateOpsTicketRequest,
) -> AppResult<OpsTicketSummaryDto> {
    let clean_passenger_name = match req.passenger_name {
        Some(n) => {
            let trimmed = n.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::Validation(
                    "passenger_name cannot be empty".to_string(),
                ));
            }
            Some(trimmed)
        }
        None => None,
    };

    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    #[derive(FromRow)]
    struct TicketEditRow {
        booking_id: Uuid,
        trip_id: Uuid,
        from_stop_seq: i32,
        to_stop_seq: i32,
        booking_status: String,
        seat_id: Uuid,
        boarding_status: String,
        departure_at: DateTime<Utc>,
    }

    let existing: TicketEditRow = sqlx::query_as(
        r#"
        SELECT tk.booking_id, b.trip_id, b.from_stop_seq, b.to_stop_seq,
               b.status AS booking_status, tk.seat_id, tk.boarding_status, t.departure_at
        FROM tickets tk
        JOIN bookings b ON b.id = tk.booking_id
        JOIN trips t ON t.id = b.trip_id
        WHERE tk.id = $1
        FOR UPDATE OF tk
        "#,
    )
    .bind(ticket_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Ticket not found".to_string()))?;

    if existing.boarding_status == "CANCELLED" || existing.booking_status == "CANCELLED" {
        return Err(AppError::Conflict("Cannot modify a cancelled ticket".to_string()));
    }

    if let Some(tpl_id) = req.ticket_template_id {
        let tpl_exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM ticket_templates WHERE id = $1)")
                .bind(tpl_id)
                .fetch_one(&mut *tx)
                .await?;
        if !tpl_exists {
            return Err(AppError::NotFound("Ticket template not found".to_string()));
        }
    }

    let mut final_seat_id = existing.seat_id;
    let mut new_qr: Option<(String, String)> = None;

    if let Some(new_seat_id) = req.new_seat_id {
        if new_seat_id != existing.seat_id {
            if existing.boarding_status != "ISSUED" {
                return Err(AppError::Conflict(format!(
                    "Cannot change seat when boarding_status is {}",
                    existing.boarding_status
                )));
            }

            let expected_segments = (existing.to_stop_seq - existing.from_stop_seq) as usize;
            let now = Utc::now();

            // Lock target seat segments
            let target_rows: Vec<(String, Option<DateTime<Utc>>)> = sqlx::query_as(
                r#"
                SELECT status, expires_at
                FROM seat_availability
                WHERE trip_id = $1 AND seat_id = $2
                  AND segment_seq >= $3 AND segment_seq < $4
                ORDER BY segment_seq ASC
                FOR UPDATE
                "#,
            )
            .bind(existing.trip_id)
            .bind(new_seat_id)
            .bind(existing.from_stop_seq)
            .bind(existing.to_stop_seq)
            .fetch_all(&mut *tx)
            .await?;

            if target_rows.len() != expected_segments {
                return Err(AppError::NotFound(
                    "Target seat does not belong to the trip's bus layout".to_string(),
                ));
            }

            let target_free = target_rows.iter().all(|(st, exp)| {
                st == "AVAILABLE" || (st == "LOCKED" && exp.is_some_and(|t| t <= now))
            });
            if !target_free {
                return Err(AppError::Conflict(
                    "Target seat is already booked, locked, or blocked for this journey segment"
                        .to_string(),
                ));
            }

            let new_status = if existing.booking_status == "CONFIRMED" {
                "BOOKED"
            } else {
                "LOCKED"
            };

            let (hold_id, expires_at): (Option<Uuid>, Option<DateTime<Utc>>) = sqlx::query_as(
                "SELECT hold_id, expires_at FROM seat_availability WHERE trip_id = $1 AND seat_id = $2 AND segment_seq = $3",
            )
            .bind(existing.trip_id)
            .bind(existing.seat_id)
            .bind(existing.from_stop_seq)
            .fetch_one(&mut *tx)
            .await?;

            // Release old seat segments
            sqlx::query(
                r#"
                UPDATE seat_availability
                SET status = 'AVAILABLE', hold_id = NULL, expires_at = NULL
                WHERE trip_id = $1 AND seat_id = $2
                  AND segment_seq >= $3 AND segment_seq < $4
                "#,
            )
            .bind(existing.trip_id)
            .bind(existing.seat_id)
            .bind(existing.from_stop_seq)
            .bind(existing.to_stop_seq)
            .execute(&mut *tx)
            .await?;

            // Occupy new seat segments
            sqlx::query(
                r#"
                UPDATE seat_availability
                SET status = $5, hold_id = $6, expires_at = $7
                WHERE trip_id = $1 AND seat_id = $2
                  AND segment_seq >= $3 AND segment_seq < $4
                "#,
            )
            .bind(existing.trip_id)
            .bind(new_seat_id)
            .bind(existing.from_stop_seq)
            .bind(existing.to_stop_seq)
            .bind(new_status)
            .bind(hold_id)
            .bind(expires_at)
            .execute(&mut *tx)
            .await?;

            if existing.booking_status == "CONFIRMED" {
                let seat_number: String =
                    sqlx::query_scalar("SELECT seat_number FROM seats WHERE id = $1")
                        .bind(new_seat_id)
                        .fetch_one(&mut *tx)
                        .await?;
                let priv_key_bytes: Vec<u8> =
                    sqlx::query_scalar("SELECT private_key_enc FROM tenants WHERE id = $1")
                        .bind(tenant_id)
                        .fetch_one(&mut *tx)
                        .await?;
                let key_array: [u8; 32] = priv_key_bytes.try_into().map_err(|_| {
                    AppError::Internal("Invalid tenant signing key length".to_string())
                })?;
                let payload = TicketQrPayload {
                    ticket_id,
                    tenant_id,
                    trip_id: existing.trip_id,
                    seat_number,
                    from_stop_seq: existing.from_stop_seq,
                    to_stop_seq: existing.to_stop_seq,
                    exp_unix: (existing.departure_at + Duration::hours(48)).timestamp(),
                };
                new_qr = Some(sign_qr_payload(&payload, &key_array)?);
            }

            final_seat_id = new_seat_id;
        }
    }

    let (qr_p, qr_s) = match new_qr {
        Some((p, s)) => (Some(p), Some(s)),
        None => (None, None),
    };

    sqlx::query(
        r#"
        UPDATE tickets
        SET passenger_name = COALESCE($2, passenger_name),
            passenger_phone = COALESCE($3, passenger_phone),
            seat_id = $4,
            ticket_template_id = COALESCE($5, ticket_template_id),
            custom_data = COALESCE($6, custom_data),
            qr_payload = COALESCE($7, qr_payload),
            qr_signature = COALESCE($8, qr_signature),
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(ticket_id)
    .bind(clean_passenger_name)
    .bind(req.passenger_phone)
    .bind(final_seat_id)
    .bind(req.ticket_template_id)
    .bind(req.custom_data)
    .bind(qr_p)
    .bind(qr_s)
    .execute(&mut *tx)
    .await?;

    let items = fetch_ops_tickets_filtered(&mut tx, Some(existing.booking_id), None, None, None).await?;
    tx.commit().await?;

    items
        .into_iter()
        .find(|t| t.ticket_id == ticket_id)
        .ok_or_else(|| AppError::NotFound("Updated ticket not found".to_string()))
}

pub async fn cancel_ops_booking(
    pool: &PgPool,
    tenant_id: Uuid,
    booking_id: Uuid,
) -> AppResult<OpsBookingDetailDto> {
    let mut tx = begin_tenant_tx(pool, tenant_id).await?;

    let (trip_id, from_seq, to_seq, status): (Uuid, i32, i32, String) = sqlx::query_as(
        "SELECT trip_id, from_stop_seq, to_stop_seq, status FROM bookings WHERE id = $1 FOR UPDATE",
    )
    .bind(booking_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Booking not found".to_string()))?;

    if matches!(status.as_str(), "CANCELLED" | "REFUNDED" | "EXPIRED") {
        return Err(AppError::Conflict(format!(
            "Booking is already in status {status}"
        )));
    }

    let seat_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT seat_id FROM tickets WHERE booking_id = $1",
    )
    .bind(booking_id)
    .fetch_all(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE seat_availability
        SET status = 'AVAILABLE', hold_id = NULL, expires_at = NULL
        WHERE trip_id = $1
          AND seat_id = ANY($2)
          AND segment_seq >= $3 AND segment_seq < $4
          AND status IN ('BOOKED', 'LOCKED')
        "#,
    )
    .bind(trip_id)
    .bind(&seat_ids)
    .bind(from_seq)
    .bind(to_seq)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE tickets SET boarding_status = 'CANCELLED', updated_at = NOW() WHERE booking_id = $1 AND boarding_status = 'ISSUED'",
    )
    .bind(booking_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE bookings SET status = 'CANCELLED', updated_at = NOW() WHERE id = $1")
        .bind(booking_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    get_ops_booking_detail(pool, tenant_id, booking_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_color_and_prefix_validation_work() {
        assert_eq!(normalize_hex_color(Some("#1e3a8a"), "#000000").unwrap(), "#1E3A8A");
        assert_eq!(normalize_hex_color(Some("abc"), "#000000").unwrap(), "#ABC");
        assert!(normalize_hex_color(Some("not-hex"), "#000000").is_err());

        assert_eq!(normalize_prefix(Some("vip"), "JT").unwrap(), "VIP");
        assert!(normalize_prefix(Some("bad-prefix!"), "JT").is_err());
        assert!(normalize_prefix(Some("TOOLONGPREFIX"), "JT").is_err());
    }

    #[test]
    fn render_ticket_html_escapes_user_input() {
        let dto = RenderedTicketDto {
            ticket_id: None,
            ticket_number: "TK-001".to_string(),
            pnr: "VIP-123456".to_string(),
            template_id: None,
            template_name: "Custom".to_string(),
            layout_style: "MODERN_CARD".to_string(),
            company_display_name: "VIP <Coach>".to_string(),
            logo_url: None,
            primary_color: "#1E3A8A".to_string(),
            accent_color: "#F59E0B".to_string(),
            header_text: Some("PASS".to_string()),
            subheader_text: None,
            passenger_name: "<script>alert(1)</script>".to_string(),
            passenger_phone: None,
            route_name: "Accra - Kumasi".to_string(),
            origin_stop: "Circle".to_string(),
            destination_stop: "Asafo".to_string(),
            departure_at: Utc::now(),
            bus_plate: "GR-100".to_string(),
            bus_class: "EXECUTIVE".to_string(),
            layout_type: "2+1".to_string(),
            seat_number: "1C".to_string(),
            seat_position: "SINGLE".to_string(),
            seat_tier: "VIP".to_string(),
            ticket_type_name: None,
            fare_minor: 15000,
            currency: "GHS".to_string(),
            boarding_status: "ISSUED".to_string(),
            qr_payload: "abc".to_string(),
            qr_signature: "def".to_string(),
            boarding_instructions: None,
            luggage_policy: None,
            terms_and_conditions: None,
            footer_text: None,
            support_phone: None,
            support_email: None,
            website_url: None,
            display_options: serde_json::json!({}),
            custom_fields: serde_json::json!([
                { "key": "lounge", "label": "Lounge", "value": "Gate <1>" }
            ]),
            custom_data: serde_json::json!({ "bag_tag": "BG-42" }),
            rendered_html: String::new(),
        };
        let html = render_ticket_html(&dto);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("VIP &lt;Coach&gt;"));
        assert!(html.contains("GHS 150.00"));
        assert!(html.contains("Gate &lt;1&gt;"));
        assert!(html.contains("BG-42"));

        let mut hidden_qr_dto = dto;
        hidden_qr_dto.display_options = serde_json::json!({ "show_qr_code": false, "show_bus_plate": false });
        let hidden_html = render_ticket_html(&hidden_qr_dto);
        assert!(!hidden_html.contains("QR:"));
        assert!(!hidden_html.contains("GR-100"));
    }
}
