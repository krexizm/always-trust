#[path = "../src/pure.rs"]
mod pure;

use pure::*;

fn main() {
   let defaults = Options::default();
   assert!(defaults.domain);
   assert!(defaults.file);
   assert!(defaults.no_delete_safety);
   assert!(defaults.confirm_modal);

   // Defaults: all three popup bypasses are active and delete asks first.
   assert!(defaults.suppresses_domain_popup());
   assert!(defaults.suppresses_file_popup());
   assert_eq!(defaults.delete_plan(true), DeletePlan::Confirm);
   assert_eq!(defaults.delete_plan(false), DeletePlan::Ignore);

   // Each toggle independently gates its own behaviour.
   let no_domain = Options {
      domain: false,
      ..defaults
   };
   assert!(!no_domain.suppresses_domain_popup());
   assert!(no_domain.suppresses_file_popup());
   assert_eq!(no_domain.delete_plan(true), DeletePlan::Confirm);

   let no_file = Options {
      file: false,
      ..defaults
   };
   assert!(no_file.suppresses_domain_popup());
   assert!(!no_file.suppresses_file_popup());

   // noDeleteSafety off leaves Discord's delete flow alone even if confirmModal is set.
   let with_safety = Options {
      no_delete_safety: false,
      ..defaults
   };
   assert_eq!(with_safety.delete_plan(true), DeletePlan::Ignore);

   // noDeleteSafety on without confirmModal deletes directly; missing guild still ignored.
   let direct = Options {
      confirm_modal: false,
      ..defaults
   };
   assert_eq!(direct.delete_plan(true), DeletePlan::Delete);
   assert_eq!(direct.delete_plan(false), DeletePlan::Ignore);

   let both_delete_off = Options {
      no_delete_safety: false,
      confirm_modal: false,
      ..defaults
   };
   assert_eq!(both_delete_off.delete_plan(true), DeletePlan::Ignore);

   // Upstream restartNeeded only for domain, file and noDeleteSafety.
   assert!(defaults.needs_restart_for(SettingKey::Domain));
   assert!(defaults.needs_restart_for(SettingKey::File));
   assert!(defaults.needs_restart_for(SettingKey::NoDeleteSafety));
   assert!(!defaults.needs_restart_for(SettingKey::ConfirmModal));

   // Native options wire uses the four upstream booleans in order.
   assert_eq!(encode_options(defaults), "1,1,1,1");
   assert_eq!(
      encode_options(Options {
         domain: false,
         file: true,
         no_delete_safety: false,
         confirm_modal: true,
      }),
      "0,1,0,1"
   );

   // Confirmation modal strings match Equicord's HandleGuildDeleteModal.
   assert_eq!(DELETE_CONFIRM_TITLE, "Delete server?");
   assert_eq!(DELETE_CONFIRM_BODY, "It's permanent, if that wasn't obvious.");
   assert_eq!(DELETE_CONFIRM_TEXT, "Delete");
   assert_eq!(DELETE_CANCEL_TEXT, "Cancel");

   // Native DELETE_GUILD command wire and snowflake sanity.
   assert!(!is_plausible_guild_id(0));
   assert!(!is_plausible_guild_id(1));
   assert!(is_plausible_guild_id(1 << 22));
   let guild_id = 1_234_567_890_123_456_789u64;
   assert!(is_plausible_guild_id(guild_id));
   let wire = format_delete_guild_command(guild_id);
   assert_eq!(wire, format!("DELETE_GUILD\t{guild_id}"));
   assert_eq!(parse_delete_guild_command(&wire), Ok(guild_id));
   assert!(parse_delete_guild_command("DELETE_GUILD").is_err());
   assert!(parse_delete_guild_command("DELETE_GUILD\t").is_err());
   assert!(parse_delete_guild_command("DELETE_GUILD\t0").is_err());
   assert!(parse_delete_guild_command("DELETE_GUILD\t1").is_err());
   assert!(parse_delete_guild_command("DELETE_GUILD\t123\textra").is_err());
   assert!(parse_delete_guild_command("DELETE_GUILD\t-5").is_err());
   assert!(parse_delete_guild_command("OTHER\t123456789012345678").is_err());

   println!("selfcheck ok");
}
