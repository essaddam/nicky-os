//! Rejeu public des fixtures Demo et comptes de la façade : recopie du banc
//! `mesures-objets-demo-20261122/banc/src/main.rs` (section « rejeu public »),
//! inchangée hormis la visibilité.
use crate::formules::{self, Constantes, arc_str, noeuds};
use moli_core::{Device, DeviceId, InstanceId, Value};
use moli_modules::{Module, health::{Cadence, Health}, wire::{CHUNK, Description}};
use moli_runtime::mqtt::legacy::Spec;
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path, sync::Arc};

