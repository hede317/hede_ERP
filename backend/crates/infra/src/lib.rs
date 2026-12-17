// 品牌标识统一为 hede_ERP，crate 名保留大写 ERP 以与产品名一致。
#![allow(non_snake_case)]

pub mod database;
pub mod repositories;

pub use database::{migrate, new_pool};
