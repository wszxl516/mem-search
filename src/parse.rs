use anyhow::{Context, Result};

pub fn parse_i32(input: &str) -> Result<i32> {
    input.trim().parse::<i32>().context("expected decimal pid")
}

pub fn parse_u64(input: &str) -> Result<u64> {
    let input = input.trim();
    if let Some(hex) = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).context("expected hex u64")
    } else {
        input.parse::<u64>().context("expected decimal u64")
    }
}

pub fn parse_i8(input: &str) -> Result<i8> {
    let input = input.trim();
    if let Some(hex) = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
    {
        i8::from_str_radix(hex, 16).context("expected hex i8")
    } else {
        input.parse::<i8>().context("expected decimal i8")
    }
}

pub fn parse_i16(input: &str) -> Result<i16> {
    let input = input.trim();
    if let Some(hex) = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
    {
        i16::from_str_radix(hex, 16).context("expected hex i16")
    } else {
        input.parse::<i16>().context("expected decimal i16")
    }
}

pub fn parse_u8(input: &str) -> Result<u8> {
    let input = input.trim();
    if let Some(hex) = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
    {
        u8::from_str_radix(hex, 16).context("expected hex u8")
    } else {
        input.parse::<u8>().context("expected decimal u8")
    }
}

pub fn parse_u16(input: &str) -> Result<u16> {
    let input = input.trim();
    if let Some(hex) = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
    {
        u16::from_str_radix(hex, 16).context("expected hex u16")
    } else {
        input.parse::<u16>().context("expected decimal u16")
    }
}

pub fn parse_u32(input: &str) -> Result<u32> {
    let input = input.trim();
    if let Some(hex) = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16).context("expected hex u32")
    } else {
        input.parse::<u32>().context("expected decimal u32")
    }
}

pub fn parse_i64(input: &str) -> Result<i64> {
    let input = input.trim();
    if let Some(hex) = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
    {
        i64::from_str_radix(hex, 16).context("expected hex i64")
    } else {
        input.parse::<i64>().context("expected decimal i64")
    }
}

pub fn parse_f32(input: &str) -> Result<f32> {
    input.trim().parse::<f32>().context("expected decimal f32")
}

pub fn parse_f64(input: &str) -> Result<f64> {
    input.trim().parse::<f64>().context("expected decimal f64")
}
