//! Plugins: transformations of a booked ledger, run in the order the journal
//! names them.
//!
//! A plugin is any type that implements [`Plugin`]. The [`Registry`] finds
//! plugins by name; [`Registry::builtin`] holds Rust versions of Beancount's
//! built-in plugins, under their Beancount names. Python plugins are not
//! supported: a name the registry does not know gives a warning.

mod checks;
mod transforms;

use std::collections::BTreeMap;

use crate::core::{Code, Diagnostic, FileId, Ledger, Location, SourceFile};
use crate::syntax::{ItemKind, Undated};

pub use checks::{
    CheckCommodity, CoherentCost, LeafOnly, NoDuplicates, NoUnused, OneCommodity, SellGains,
    UniquePrices,
};
pub use transforms::{AutoAccounts, CloseTree, ImplicitPrices};

/// A transformation of a ledger: may add, change or remove directives and
/// add diagnostics. It must not read files, the clock or the environment.
pub trait Plugin {
    /// Runs the plugin with the configuration string of the `plugin` directive.
    fn run(&self, ledger: Ledger, config: Option<&str>) -> Ledger;
}

/// Plugins by name.
#[derive(Default)]
pub struct Registry {
    plugins: BTreeMap<String, Box<dyn Plugin>>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// The built-in plugins, each under its short name and under
    /// `beancount.plugins.<name>`.
    pub fn builtin() -> Self {
        let mut r = Self::new();
        r.add_builtin("implicit_prices", ImplicitPrices);
        r.add_builtin("auto_accounts", AutoAccounts);
        r.add_builtin("close_tree", CloseTree);
        r.add_builtin("noduplicates", NoDuplicates);
        r.add_builtin("sellgains", SellGains);
        r.add_builtin("onecommodity", OneCommodity);
        r.add_builtin("check_commodity", CheckCommodity);
        r.add_builtin("leafonly", LeafOnly);
        r.add_builtin("nounused", NoUnused);
        r.add_builtin("unique_prices", UniquePrices);
        r.add_builtin("coherent_cost", CoherentCost);
        r
    }

    fn add_builtin(&mut self, name: &str, plugin: impl Plugin + Clone + 'static) {
        self.register(format!("beancount.plugins.{name}"), plugin.clone());
        self.register(name, plugin);
    }

    /// Registers a plugin under `name`, replacing any plugin of that name.
    pub fn register(&mut self, name: impl Into<String>, plugin: impl Plugin + 'static) {
        self.plugins.insert(name.into(), Box::new(plugin));
    }

    /// The plugin registered under `name`.
    pub fn get(&self, name: &str) -> Option<&dyn Plugin> {
        self.plugins.get(name).map(|p| p.as_ref())
    }

    /// Registered names, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.plugins.keys().map(String::as_str)
    }
}

/// A `plugin` directive found in the files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCall {
    /// Plugin name.
    pub name: String,
    /// Configuration string.
    pub config: Option<String>,
    /// Where the directive is.
    pub location: Location,
}

/// The `plugin` directives of all files, in load order.
pub fn plugin_calls(files: &[SourceFile]) -> Vec<PluginCall> {
    files
        .iter()
        .enumerate()
        .flat_map(|(i, f)| {
            f.syntax
                .items
                .iter()
                .filter_map(move |item| match &item.kind {
                    ItemKind::Undated(Undated::Plugin { name, config }, _) => Some(PluginCall {
                        name: name.clone(),
                        config: config.clone(),
                        location: Location {
                            file: FileId(i),
                            span: item.span,
                        },
                    }),
                    _ => None,
                })
        })
        .collect()
}

/// Runs the plugins named by `calls`, in order; unknown names give a warning.
pub fn run(mut ledger: Ledger, calls: &[PluginCall], registry: &Registry) -> Ledger {
    for call in calls {
        match registry.get(&call.name) {
            Some(plugin) => ledger = plugin.run(ledger, call.config.as_deref()),
            None => {
                let message = format!("plugin {} is not available and was skipped", call.name);
                ledger.diagnostics.push(Diagnostic::new(
                    Code::UnknownPlugin,
                    message,
                    call.location,
                ));
            }
        }
    }
    ledger
}
