//! 移植自原项目 `SoCommercialAmounts`：销售报价转单、订单和开票共用的成交金额口径。
//! Java BigDecimal HALF_UP 对应 rust_decimal 的 MidpointAwayFromZero。

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AmountError {
    #[error("税率和折扣率必须在零到一百之间")]
    PercentageOutOfRange,
    #[error("成交数量和单价不能为负数")]
    NegativeQuantityOrPrice,
    #[error("成交金额分摊数量超出原业务范围")]
    PartitionOutOfRange,
    #[error("金额计算溢出")]
    Overflow,
}

impl AmountError {
    pub fn key(&self) -> &'static str {
        match self {
            AmountError::PercentageOutOfRange => "amount.percent_range",
            AmountError::NegativeQuantityOrPrice => "amount.negative",
            AmountError::PartitionOutOfRange => "amount.partition",
            AmountError::Overflow => "amount.overflow",
        }
    }
}

/// 成交行的计价依据。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineInput {
    pub quantity: Option<Decimal>,
    pub unit_price: Option<Decimal>,
    pub discount_percent: Option<Decimal>,
    pub tax_rate: Option<Decimal>,
}

/// 一行成交金额。
#[derive(Debug, Clone, Serialize)]
pub struct LineAmount {
    pub original_amount: Decimal,
    pub line_discount_amount: Decimal,
    pub order_discount_amount: Decimal,
    pub net_amount: Decimal,
    pub tax_amount: Decimal,
    pub total_amount: Decimal,
}

/// 完整成交金额及精确到分的分摊结果。
#[derive(Debug, Clone, Serialize)]
pub struct Calculation {
    pub lines: Vec<LineAmount>,
    pub net_amount: Decimal,
    pub tax_amount: Decimal,
    pub total_amount: Decimal,
    pub order_discount_amount: Decimal,
}

fn zero(value: Option<Decimal>) -> Decimal {
    value.unwrap_or(Decimal::ZERO)
}

fn money(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

fn require_percentage(value: Option<Decimal>) -> Result<(), AmountError> {
    if let Some(v) = value {
        if v < Decimal::ZERO || v > Decimal::from(100) {
            return Err(AmountError::PercentageOutOfRange);
        }
    }
    Ok(())
}

fn percentage(amount: Decimal, rate: Option<Decimal>) -> Result<Decimal, AmountError> {
    let base = amount * zero(rate);
    let divided = base.checked_div(Decimal::from(100)).ok_or(AmountError::Overflow)?;
    Ok(money(divided))
}

/// 用两次累计金额之差计算本次数量金额，确保最后一次精确补齐。
pub fn partition_amount(
    amount: Decimal,
    total_quantity: Decimal,
    previous_quantity: Decimal,
    quantity: Decimal,
) -> Result<Decimal, AmountError> {
    if total_quantity <= Decimal::ZERO
        || previous_quantity < Decimal::ZERO
        || quantity < Decimal::ZERO
        || previous_quantity + quantity > total_quantity
    {
        return Err(AmountError::PartitionOutOfRange);
    }
    let before = (amount * previous_quantity)
        .checked_div(total_quantity)
        .ok_or(AmountError::Overflow)?;
    let after = (amount * (previous_quantity + quantity))
        .checked_div(total_quantity)
        .ok_or(AmountError::Overflow)?;
    Ok(money(after) - money(before))
}

/// 计算成交行金额并按含税金额权重分摊整单折扣。
pub fn calculate(inputs: &[LineInput], order_discount_rate: Decimal) -> Result<Calculation, AmountError> {
    require_percentage(Some(order_discount_rate))?;

    let mut before: Vec<LineAmount> = Vec::with_capacity(inputs.len());
    let mut gross = money(Decimal::ZERO);

    for input in inputs {
        require_percentage(input.discount_percent)?;
        require_percentage(input.tax_rate)?;
        let quantity = zero(input.quantity);
        let price = zero(input.unit_price);
        if quantity < Decimal::ZERO || price < Decimal::ZERO {
            return Err(AmountError::NegativeQuantityOrPrice);
        }
        let original = money(quantity * price);
        let discount = percentage(original, input.discount_percent)?;
        let net = original - discount;
        let tax = percentage(net, input.tax_rate)?;
        let total = net + tax;
        gross += total;
        before.push(LineAmount {
            original_amount: original,
            line_discount_amount: discount,
            order_discount_amount: Decimal::ZERO,
            net_amount: net,
            tax_amount: tax,
            total_amount: total,
        });
    }

    let order_discount = percentage(gross, Some(order_discount_rate))?;
    let mut previous_gross = Decimal::ZERO;
    let mut net_total = money(Decimal::ZERO);
    let mut tax_total = money(Decimal::ZERO);
    let mut results = Vec::with_capacity(before.len());

    for line in before {
        let line_gross = line.total_amount;
        let apportioned = if gross.is_zero() {
            Decimal::ZERO
        } else {
            partition_amount(order_discount, gross, previous_gross, line_gross)?
        };
        let total = line_gross - apportioned;
        let net = if line_gross.is_zero() {
            money(Decimal::ZERO)
        } else {
            let raw = (line.net_amount * total)
                .checked_div(line_gross)
                .ok_or(AmountError::Overflow)?;
            money(raw)
        };
        let tax = total - net;
        results.push(LineAmount {
            original_amount: line.original_amount,
            line_discount_amount: line.line_discount_amount,
            order_discount_amount: apportioned,
            net_amount: net,
            tax_amount: tax,
            total_amount: total,
        });
        net_total += net;
        tax_total += tax;
        previous_gross += line_gross;
    }

    Ok(Calculation {
        lines: results,
        net_amount: net_total,
        tax_amount: tax_total,
        total_amount: net_total + tax_total,
        order_discount_amount: order_discount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).expect("valid decimal")
    }

    #[test]
    fn allocates_order_discount_across_tax_bases() {
        let result = calculate(
            &[
                LineInput {
                    quantity: Some(d("10")),
                    unit_price: Some(d("100")),
                    discount_percent: Some(d("10")),
                    tax_rate: Some(d("13")),
                },
                LineInput {
                    quantity: Some(d("1")),
                    unit_price: Some(d("183")),
                    discount_percent: Some(d("0")),
                    tax_rate: Some(d("0")),
                },
            ],
            d("10"),
        )
        .expect("calculation");

        assert_eq!(result.order_discount_amount, d("120.00"));
        assert_eq!(result.net_amount, d("974.70"));
        assert_eq!(result.tax_amount, d("105.30"));
        assert_eq!(result.total_amount, d("1080.00"));
        assert_eq!(result.lines[0].net_amount, d("810.00"));
    }

    #[test]
    fn slices_add_up_to_source_exactly() {
        let amount = d("10.00");
        let total = d("3");
        let first = partition_amount(amount, total, d("0"), d("1")).expect("first");
        let second = partition_amount(amount, total, d("1"), d("1")).expect("second");
        let third = partition_amount(amount, total, d("2"), d("1")).expect("third");
        assert_eq!(first + second + third, amount);
        assert_eq!((first, second, third), (d("3.33"), d("3.34"), d("3.33")));
    }
}
