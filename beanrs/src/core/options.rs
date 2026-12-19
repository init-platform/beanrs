//! Journal options, read from `option` directives of the top-level file.

use std::collections::BTreeMap;
use std::str::FromStr;

use rust_decimal::Decimal;

use super::diagnostic::{Code, Diagnostic, Location};
use crate::syntax::{Account, Booking, Currency};

/// Which built-in plugins the loader runs before the plugins of the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginMode {
    /// Run the built-in plugins first (the default).
    Default,
    /// Run only the plugins named in the journal.
    Raw,
}

/// The options of a journal, with their documented defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// `title`
    pub title: Option<String>,
    /// Root names: `name_assets`, `name_liabilities`, `name_equity`, `name_income`, `name_expenses`.
    pub root_names: [String; 5],
    /// `account_previous_balances`
    pub account_previous_balances: String,
    /// `account_previous_earnings`
    pub account_previous_earnings: String,
    /// `account_previous_conversions`
    pub account_previous_conversions: String,
    /// `account_current_earnings`
    pub account_current_earnings: String,
    /// `account_current_conversions`
    pub account_current_conversions: String,
    /// `account_rounding`: where rounding residuals are posted, if set.
    pub account_rounding: Option<String>,
    /// `conversion_currency`
    pub conversion_currency: String,
    /// `inferred_tolerance_default` per currency.
    pub tolerance_defaults: BTreeMap<Currency, Decimal>,
    /// `inferred_tolerance_default` for `*`, used for any other currency.
    pub tolerance_default_any: Decimal,
    /// `inferred_tolerance_multiplier` (also `tolerance_multiplier`).
    pub tolerance_multiplier: Decimal,
    /// `infer_tolerance_from_cost`
    pub infer_tolerance_from_cost: bool,
    /// `use_legacy_fixed_tolerances`
    pub legacy_fixed_tolerances: bool,
    /// `documents`
    pub documents: Vec<String>,
    /// `operating_currency`
    pub operating_currencies: Vec<Currency>,
    /// `render_commas`
    pub render_commas: bool,
    /// `plugin_processing_mode`
    pub plugin_mode: PluginMode,
    /// `booking_method`: the default for accounts that do not name one.
    pub booking: Booking,
    /// `long_string_maxlines`
    pub long_string_maxlines: usize,
    /// `display_precision` per currency.
    pub display_precision: BTreeMap<Currency, Decimal>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: None,
            root_names: ["Assets", "Liabilities", "Equity", "Income", "Expenses"].map(String::from),
            account_previous_balances: "Opening-Balances".into(),
            account_previous_earnings: "Earnings:Previous".into(),
            account_previous_conversions: "Conversions:Previous".into(),
            account_current_earnings: "Earnings:Current".into(),
            account_current_conversions: "Conversions:Current".into(),
            account_rounding: None,
            conversion_currency: "NOTHING".into(),
            tolerance_defaults: BTreeMap::new(),
            tolerance_default_any: Decimal::ZERO,
            tolerance_multiplier: Decimal::new(5, 1),
            infer_tolerance_from_cost: false,
            legacy_fixed_tolerances: false,
            documents: Vec::new(),
            operating_currencies: Vec::new(),
            render_commas: false,
            plugin_mode: PluginMode::Default,
            booking: Booking::Strict,
            long_string_maxlines: 64,
            display_precision: BTreeMap::new(),
        }
    }
}

impl Options {
    /// Whether `account` starts with one of the five root names.
    pub fn has_valid_root(&self, account: &Account) -> bool {
        self.root_names.iter().any(|r| r == account.root())
    }

    /// The tolerance for `currency` when none can be inferred.
    pub fn default_tolerance(&self, currency: &Currency) -> Decimal {
        self.tolerance_defaults
            .get(currency)
            .copied()
            .unwrap_or(self.tolerance_default_any)
    }

    /// The account for rounding residuals: the option value if it is a full
    /// account name, else that name under the equity root.
    pub fn rounding_account(&self) -> Option<Account> {
        let value = self.account_rounding.as_deref()?;
        Account::parse(value).or_else(|| Account::parse(&format!("{}:{value}", self.root_names[2])))
    }

    /// The full name of the equity account for opening balances.
    pub fn opening_balances_account(&self) -> String {
        format!("{}:{}", self.root_names[2], self.account_previous_balances)
    }
}

/// One `option "name" "value"` directive with its place.
#[derive(Debug, Clone)]
pub struct OptionLine<'a> {
    /// Option name.
    pub name: &'a str,
    /// Option value.
    pub value: &'a str,
    /// Where it is written.
    pub location: Location,
}

/// Reads options in order; a later value of a single-valued option wins.
pub fn read_options<'a>(
    lines: impl IntoIterator<Item = OptionLine<'a>>,
) -> (Options, Vec<Diagnostic>) {
    let mut options = Options::default();
    let mut problems = Vec::new();
    for line in lines {
        if let Err((code, message)) = apply(&mut options, line.name, line.value) {
            problems.push(Diagnostic::new(code, message, line.location));
        }
    }
    (options, problems)
}

type Applied = Result<(), (Code, String)>;

fn apply(o: &mut Options, name: &str, value: &str) -> Applied {
    match name {
        "title" => o.title = Some(value.to_owned()),
        "name_assets" | "name_liabilities" | "name_equity" | "name_income" | "name_expenses" => {
            set_root(o, name, value)?
        }
        "account_previous_balances" => o.account_previous_balances = value.to_owned(),
        "account_previous_earnings" => o.account_previous_earnings = value.to_owned(),
        "account_previous_conversions" => o.account_previous_conversions = value.to_owned(),
        "account_current_earnings" => o.account_current_earnings = value.to_owned(),
        "account_current_conversions" => o.account_current_conversions = value.to_owned(),
        "account_rounding" => o.account_rounding = Some(value.to_owned()),
        "conversion_currency" => o.conversion_currency = value.to_owned(),
        "inferred_tolerance_default" => set_tolerance_default(o, value)?,
        "default_tolerance" => {
            set_tolerance_default(o, value)?;
            return deprecated(name, "inferred_tolerance_default");
        }
        "inferred_tolerance_multiplier" | "tolerance_multiplier" => {
            o.tolerance_multiplier = decimal(name, value)?
        }
        _ => return apply_more(o, name, value),
    }
    Ok(())
}

fn apply_more(o: &mut Options, name: &str, value: &str) -> Applied {
    match name {
        "infer_tolerance_from_cost" => o.infer_tolerance_from_cost = boolean(name, value)?,
        "use_legacy_fixed_tolerances" => o.legacy_fixed_tolerances = boolean(name, value)?,
        "documents" => o.documents.push(value.to_owned()),
        "operating_currency" => o.operating_currencies.push(currency(name, value)?),
        "render_commas" => o.render_commas = boolean(name, value)?,
        "plugin_processing_mode" => o.plugin_mode = plugin_mode(value)?,
        "booking_method" => o.booking = booking(value)?,
        "long_string_maxlines" => o.long_string_maxlines = parse(name, value)?,
        "display_precision" => set_display_precision(o, value)?,
        "experiment_explicit_tolerances" => {}
        "tolerance" => return deprecated(name, "inferred_tolerance_default"),
        "plugin" => return deprecated(name, "the plugin directive"),
        _ => return Err((Code::UnknownOption, format!("unknown option: {name}"))),
    }
    Ok(())
}

fn deprecated(name: &str, instead: &str) -> Applied {
    let message = format!("option {name} is deprecated; use {instead}");
    Err((Code::DeprecatedOption, message))
}

fn invalid(name: &str, value: &str) -> (Code, String) {
    (
        Code::InvalidOption,
        format!("invalid value for option {name}: {value:?}"),
    )
}

fn parse<T: FromStr>(name: &str, value: &str) -> Result<T, (Code, String)> {
    value.trim().parse().map_err(|_| invalid(name, value))
}

fn decimal(name: &str, value: &str) -> Result<Decimal, (Code, String)> {
    parse(name, value)
}

fn currency(name: &str, value: &str) -> Result<Currency, (Code, String)> {
    Currency::parse(value.trim()).ok_or_else(|| invalid(name, value))
}

fn boolean(name: &str, value: &str) -> Result<bool, (Code, String)> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => Err(invalid(name, value)),
    }
}

fn set_root(o: &mut Options, name: &str, value: &str) -> Applied {
    let index = [
        "name_assets",
        "name_liabilities",
        "name_equity",
        "name_income",
        "name_expenses",
    ]
    .iter()
    .position(|n| *n == name)
    .unwrap_or_default();
    let probe = format!("{value}:X");
    if Account::parse(&probe).is_none() {
        return Err(invalid(name, value));
    }
    o.root_names[index] = value.to_owned();
    Ok(())
}

/// `<currency>:<number>` or `*:<number>`.
fn currency_and_number(
    name: &str,
    value: &str,
) -> Result<(Option<Currency>, Decimal), (Code, String)> {
    let (left, right) = value.split_once(':').ok_or_else(|| invalid(name, value))?;
    let number = decimal(name, right)?;
    match left.trim() {
        "*" => Ok((None, number)),
        c => Ok((Some(currency(name, c)?), number)),
    }
}

fn set_tolerance_default(o: &mut Options, value: &str) -> Applied {
    match currency_and_number("inferred_tolerance_default", value)? {
        (Some(c), n) => o.tolerance_defaults.insert(c, n),
        (None, n) => Some(std::mem::replace(&mut o.tolerance_default_any, n)),
    };
    Ok(())
}

fn set_display_precision(o: &mut Options, value: &str) -> Applied {
    match currency_and_number("display_precision", value)? {
        (Some(c), n) => {
            o.display_precision.insert(c, n);
            Ok(())
        }
        (None, _) => Err(invalid("display_precision", value)),
    }
}

fn plugin_mode(value: &str) -> Result<PluginMode, (Code, String)> {
    match value {
        "default" => Ok(PluginMode::Default),
        "raw" => Ok(PluginMode::Raw),
        _ => Err(invalid("plugin_processing_mode", value)),
    }
}

/// Accepts the booking method names; `SIMPLE` and `FULL` select the default.
fn booking(value: &str) -> Result<Booking, (Code, String)> {
    match value {
        "SIMPLE" | "FULL" => Ok(Booking::Strict),
        _ => Booking::parse(value).ok_or_else(|| invalid("booking_method", value)),
    }
}
