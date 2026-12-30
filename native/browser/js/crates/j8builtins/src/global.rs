use alloc::string::String;
use alloc::vec::Vec;
use j8framework::ValueKind;

use j8framework::{Error, Scope, Value};

use crate::{Args, Installer};

struct Global;

impl Global {
    fn log<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let parts = args.iter().map(|&v| a.to_string(v).map(|s| String::from(&**s))).collect::<Result<Vec<_>, _>>()?;
        a.platform.print(&parts.join(" "));
        Ok(Value::Undefined)
    }

    fn is_nan<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Ok(a.to_number(args.at(0))?.is_nan().into())
    }

    fn is_finite<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Ok(a.to_number(args.at(0))?.is_finite().into())
    }

    fn parse_int<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        const DECIMAL: u32 = 10;
        const HEX: u32 = 16;
        /// Below this the text of a number has no exponent.
        const PLAIN: f64 = 1e21;
        /// As many digits as a number always holds exactly.
        const EXACT: usize = 15;
        if let Some(n) = args.at(0).as_number()
            && (n == 0.0 || (n.abs() >= 1.0 && n.abs() < PLAIN))
            && matches!(args.at(1).kind(), ValueKind::Undefined | ValueKind::Number(10.0))
        {
            // The text of -0 is "0".
            return Ok((n.trunc() + 0.0).into());
        }
        let s = a.to_string(args.at(0))?;
        let mut t = s.trim_start();
        let negative = t.starts_with('-');
        if t.starts_with(['-', '+']) {
            t = &t[1..];
        }
        let mut radix = match args.at(1).kind() {
            ValueKind::Undefined => 0,
            r => a.to_int32(Value::from(r))?.cast_unsigned(),
        };
        if (radix == 0 || radix == HEX) && (t.starts_with("0x") || t.starts_with("0X")) {
            t = &t[2..];
            radix = HEX;
        }
        if radix == 0 {
            radix = DECIMAL;
        }
        if !(2..=36).contains(&radix) {
            return Ok(f64::NAN.into());
        }
        let len = t.bytes().take_while(|&c| char::from(c).is_digit(radix)).count();
        let digits = &t[..len];
        let n = match len {
            0 => f64::NAN,
            // Adding digit by digit would round more than once.
            _ if radix == DECIMAL && len > EXACT => digits.parse().unwrap_or(f64::NAN),
            _ => digits.chars().filter_map(|c| c.to_digit(radix)).fold(0.0, |acc, d| acc * f64::from(radix) + f64::from(d)),
        };
        Ok((if negative { -n } else { n }).into())
    }

    fn parse_float<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        if let Some(n) = args.at(0).as_number() {
            // The text of -0 is "0".
            return Ok((n + 0.0).into());
        }
        let s = a.to_string(args.at(0))?;
        let t = s.trim_start();
        for (inf, x) in [("Infinity", f64::INFINITY), ("+Infinity", f64::INFINITY), ("-Infinity", f64::NEG_INFINITY)] {
            if t.starts_with(inf) {
                return Ok(x.into());
            }
        }
        let bytes = t.as_bytes();
        let digits = |from: usize| bytes[from..].iter().take_while(|c| c.is_ascii_digit()).count();
        let start = usize::from(t.starts_with(['-', '+']));
        let whole = digits(start);
        let mut end = start + whole;
        let mut fraction = 0;
        if bytes.get(end) == Some(&b'.') {
            fraction = digits(end + 1);
            end += 1 + fraction;
        }
        if whole + fraction == 0 {
            return Ok(f64::NAN.into());
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let first = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'-' | b'+')));
            let exponent = if first < bytes.len() { digits(first) } else { 0 };
            if exponent > 0 {
                end = first + exponent;
            }
        }
        Ok(t[..end].parse().unwrap_or(f64::NAN).into())
    }
}

impl Installer<'_, '_> {
    pub(crate) fn global(&mut self) {
        let g = self.context.global;
        self.set(g, "globalThis", g.into());
        for (name, v) in [("undefined", Value::Undefined), ("NaN", f64::NAN.into()), ("Infinity", f64::INFINITY.into())] {
            g.define(self.mc, name, j8framework::Property { slot: j8framework::Slot::Data(v), enumerable: false, writable: false, configurable: false });
        }
        let console = self.plain();
        self.method(console, "log", Global::log, 0);
        self.set(g, "console", console.into());
        self.method(g, "isNaN", Global::is_nan, 1);
        self.method(g, "isFinite", Global::is_finite, 1);
        self.method(g, "parseInt", Global::parse_int, 2);
        self.method(g, "parseFloat", Global::parse_float, 1);
    }
}
