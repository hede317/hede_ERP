// 品牌标识统一为 hede_ERP，crate 名保留大写 ERP 以与产品名一致。
#![allow(non_snake_case)]

pub mod admin;
pub mod ai_core;
pub mod ai_ext;
pub mod ai_ops;
pub mod app_sch;
pub mod auth;
pub mod biz_core;
pub mod cache;
pub mod cover;
pub mod erp;
pub mod flow;
pub mod im_core;
pub mod mes_core;
pub mod minio;
pub mod mqtt_broker;
pub mod error;
pub mod generic;
pub mod i18n_admin;
pub mod integration;
pub mod iot_core;
pub mod iot_video;
pub mod legacy;
pub mod locale;
pub mod openapi;
pub mod openapi_erp_core;
pub mod openapi_erp_ext;
pub mod openapi_report_sys;
pub mod openapi_sales;
pub mod openapi_wm_pu;
pub mod pay_core;
pub mod pdf;
pub mod pda;
pub mod report;
pub mod report_dashboard;
pub mod rbac;
pub mod routes;
pub mod search;
pub mod station;
pub mod sys_core;
pub mod workflow_core;
pub mod system;
pub mod system_day9;
pub mod table_core;
pub mod xlsx;

pub use routes::{AppState, build_router};
