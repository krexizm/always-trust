//! Pure policy for AlwaysTrust, shared with `tools/selfcheck.rs`.
//!
//! Models upstream Equicord's setting decisions and the native-to-WASM
//! command wire for feature C (guild delete).

/// The four AlwaysTrust settings, by upstream key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKey {
   Domain,
   File,
   NoDeleteSafety,
   ConfirmModal,
}

/// Snapshot of the settings as upstream defines them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
   pub domain:          bool,
   pub file:            bool,
   pub no_delete_safety: bool,
   pub confirm_modal:   bool,
}

impl Default for Options {
   fn default() -> Self {
      Self {
         domain:           true,
         file:             true,
         no_delete_safety: true,
         confirm_modal:    true,
      }
   }
}

/// What the guild-delete path should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletePlan {
   /// Leave Discord's own flow alone.
   Ignore,
   /// Show AlwaysTrust's "Delete server?" confirmation modal.
   Confirm,
   /// Delete the guild without the name prompt or confirmation modal.
   Delete,
}

impl Options {
   /// Upstream `domain`: remove the untrusted domain popup.
   #[must_use]
   pub const fn suppresses_domain_popup(self) -> bool {
      self.domain
   }

   /// Upstream `file`: remove the potentially dangerous download popup.
   #[must_use]
   pub const fn suppresses_file_popup(self) -> bool {
      self.file
   }

   /// Upstream marks domain, file and noDeleteSafety as restartNeeded; confirmModal applies live.
   #[must_use]
   pub const fn needs_restart_for(self, key: SettingKey) -> bool {
      match key {
         SettingKey::Domain | SettingKey::File | SettingKey::NoDeleteSafety => true,
         SettingKey::ConfirmModal => false,
      }
   }

   /// Upstream replaces the delete modal's name check only when `noDeleteSafety`
   /// is on. `HandleGuildDeleteModal` then checks `confirmModal`: on shows the
   /// alert and deletes on confirm, off deletes at once. A guild missing from
   /// the store is ignored.
   #[must_use]
   pub const fn delete_plan(self, guild_known: bool) -> DeletePlan {
      if !self.no_delete_safety || !guild_known {
         DeletePlan::Ignore
      } else if self.confirm_modal {
         DeletePlan::Confirm
      } else {
         DeletePlan::Delete
      }
   }
}

pub const DELETE_CONFIRM_TITLE: &str = "Delete server?";
pub const DELETE_CONFIRM_BODY: &str = "It's permanent, if that wasn't obvious.";
pub const DELETE_CONFIRM_TEXT: &str = "Delete";
pub const DELETE_CANCEL_TEXT: &str = "Cancel";

/// Native bridge options wire: `domain,file,noDeleteSafety,confirmModal` as 0/1.
#[must_use]
pub fn encode_options(options: Options) -> String {
   format!(
      "{},{},{},{}",
      u8::from(options.domain),
      u8::from(options.file),
      u8::from(options.no_delete_safety),
      u8::from(options.confirm_modal)
   )
}

pub const DELETE_GUILD_PREFIX: &str = "DELETE_GUILD\t";

/// Discord snowflakes have a nonzero timestamp component (`id >> 22`).
#[must_use]
pub const fn is_plausible_guild_id(guild_id: u64) -> bool {
   guild_id != 0 && (guild_id >> 22) != 0
}

/// Native command for feature C: `DELETE_GUILD\t<guild_id>`.
#[must_use]
pub fn format_delete_guild_command(guild_id: u64) -> String {
   format!("{DELETE_GUILD_PREFIX}{guild_id}")
}

/// Parses the only native-to-WASM command, rejecting implausible ids.
pub fn parse_delete_guild_command(line: &str) -> Result<u64, String> {
   let Some(rest) = line.strip_prefix(DELETE_GUILD_PREFIX) else {
      return Err("unknown native command".to_owned());
   };
   if rest.is_empty() || rest.contains('\t') || rest.contains(' ') {
      return Err("malformed DELETE_GUILD command".to_owned());
   }
   let guild_id = rest
      .parse::<u64>()
      .map_err(|_| "DELETE_GUILD guild id is not a decimal u64".to_owned())?;
   if !is_plausible_guild_id(guild_id) {
      return Err("DELETE_GUILD guild id is not a plausible snowflake".to_owned());
   }
   Ok(guild_id)
}
