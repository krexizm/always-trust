//! AlwaysTrust for Sunbird: port of Equicord's alwaysTrust plugin.
//!
//! The WASM wrapper owns the settings page and forwards the four booleans to
//! the native library, which hooks the client's suspicious-download classifier
//! (`file`), masked-link domain trust predicate (`domain`), and pre-modal guild
//! Delete Server handler (`noDeleteSafety`). Native guild-delete hits arrive as
//! `DELETE_GUILD\t<guild_id>` commands; the wrapper shows Equicord's "Delete
//! server?" dialog when `confirmModal` is on and sends REST `DELETE
//! /guilds/{id}` on confirm (or immediately when `confirmModal` is off).

#[allow(dead_code, reason = "policy helpers are shared with tools/selfcheck.rs")]
mod pure;

use std::{
   cell::{
      Cell,
      RefCell,
   },
   collections::HashSet,
};

use exports::sunbird::plugin::ui_handler::Event;
use pure::{
   Options as Policy,
   SettingKey,
};
use sunbird::plugin::{
   discord_write::{
      Write,
      WriteMethod,
      send as write_send,
   },
   host::{
      defer,
      sleep,
   },
   log::{
      Level,
      write as log_write,
   },
   native,
   settings,
   types::Place,
   ui::{
      Align,
      Button,
      ButtonStyle,
      Component,
      Dialog,
      DialogSize,
      Mounted,
      Node,
      Space,
      Stack,
      Text,
      TextStyle,
      open_dialog,
      toast,
   },
};

const NATIVE_DLL_URL: &str =
   "https://github.com/krexizm/always-trust/releases/latest/download/always-trust-native.dll";
const NATIVE_DLL_SHA256: &str = "719a29c3f8c96a20d7fe1d54cf9d656af0ca82c0db5ad9cf033b87ff4ce60f07";

const POLL_TAG: u32 = 0;
const DELETE_GUILD_TAG: u32 = 0x10;
const DIALOG_ROOT_TAG: u32 = 1;
const DIALOG_CANCEL_TAG: u32 = 2;
const DIALOG_CONFIRM_TAG: u32 = 3;

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(
      key = "domain",
      title = "Remove untrusted domain popup",
      description = "Remove the untrusted domain popup when opening links",
      default = true
   )]
   domain:           bool,
   #[setting(
      key = "file",
      title = "Remove dangerous download popup",
      description = "Remove the 'Potentially Dangerous Download' popup when opening links",
      default = true
   )]
   file:             bool,
   #[setting(
      key = "noDeleteSafety",
      title = "Remove server deletion safety",
      description = "Removes the enter server name requirement when deleting a server",
      default = true
   )]
   no_delete_safety: bool,
   #[setting(
      key = "confirmModal",
      title = "Delete server confirmation",
      description = "Should a \"are you sure you want to delete\" modal be shown?",
      default = true
   )]
   confirm_modal:    bool,
}

struct DeleteDialog {
   guild_id: u64,
   _mounted: Mounted,
}

thread_local! {
   static NATIVE_LIB: Cell<Option<u32>> = const { Cell::new(None) };
   static DELETE_DIALOG: RefCell<Option<DeleteDialog>> = const { RefCell::new(None) };
   static IN_FLIGHT: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

fn policy_of(options: &Options) -> Policy {
   Policy {
      domain:           options.domain,
      file:             options.file,
      no_delete_safety: options.no_delete_safety,
      confirm_modal:    options.confirm_modal,
   }
}

fn log(level: Level, text: &str) {
   log_write(level, text);
}

fn push_options(library: u32, policy: Policy) {
   let wire = pure::encode_options(policy);
   match native::call(library, "always_trust_set_options", wire.as_bytes()) {
      Ok(Some(reply)) if reply.as_slice() == b"ok" => {},
      Ok(Some(reply)) => log(
         Level::Warn,
         &format!(
            "native options rejected: {}",
            String::from_utf8_lossy(&reply)
         ),
      ),
      Ok(None) => log(Level::Warn, "native options handler returned no reply"),
      Err(err) => log(Level::Warn, &format!("native options call failed: {err}")),
   }
}

fn button_node(tag: u32, label: &str, style: ButtonStyle) -> Result<Node, String> {
   Node::create(
      tag,
      &Component::Button(Button {
         label: label.to_owned(),
         icon: None,
         style,
         active: false,
         disabled: false,
      }),
   )
   .map_err(|err| err.name().to_owned())
}

fn open_delete_dialog(guild_id: u64) -> Result<(), String> {
   let root = Node::create(
      DIALOG_ROOT_TAG,
      &Component::Column(Stack {
         gap:   Space::Sm,
         align: Align::Stretch,
         wrap:  false,
      }),
   )
   .map_err(|err| err.name().to_owned())?;
   let body = Node::create(
      DIALOG_ROOT_TAG,
      &Component::Text(Text {
         value: pure::DELETE_CONFIRM_BODY.to_owned(),
         style: TextStyle::Body,
         color: None,
      }),
   )
   .map_err(|err| err.name().to_owned())?;
   root.insert(&body, None);

   let footer = Node::create(
      DIALOG_ROOT_TAG,
      &Component::Row(Stack {
         gap:   Space::Sm,
         align: Align::Center,
         wrap:  false,
      }),
   )
   .map_err(|err| err.name().to_owned())?;
   let cancel = button_node(DIALOG_CANCEL_TAG, pure::DELETE_CANCEL_TEXT, ButtonStyle::Secondary)?;
   let confirm = button_node(DIALOG_CONFIRM_TAG, pure::DELETE_CONFIRM_TEXT, ButtonStyle::Danger)?;
   footer.insert(&cancel, None);
   footer.insert(&confirm, None);

   let mounted = open_dialog(
      &Dialog {
         title:    pure::DELETE_CONFIRM_TITLE.to_owned(),
         subtitle: None,
         size:     DialogSize::Small,
      },
      &root,
      Some(&footer),
   )
   .map_err(|err| err.name().to_owned())?;
   DELETE_DIALOG.with_borrow_mut(|slot| {
      *slot = Some(DeleteDialog {
         guild_id,
         _mounted: mounted,
      });
   });
   Ok(())
}

fn take_delete_dialog() -> Option<u64> {
   DELETE_DIALOG.with_borrow_mut(Option::take).map(|dialog| {
      let guild_id = dialog.guild_id;
      drop(dialog);
      guild_id
   })
}

fn handle_native_command(line: &str) -> Result<(), String> {
   let guild_id = pure::parse_delete_guild_command(line)?;
   let policy = policy_of(&Options::load());
   if !policy.no_delete_safety {
      log(
         Level::Warn,
         &format!("guild_delete: ignoring command while noDeleteSafety is off (guild_id={guild_id})"),
      );
      return Ok(());
   }
   if policy.confirm_modal {
      if DELETE_DIALOG.with_borrow(|slot| slot.is_some()) {
         log(
            Level::Warn,
            &format!("guild_delete: confirmation already open; ignoring guild_id={guild_id}"),
         );
         return Ok(());
      }
      match open_delete_dialog(guild_id) {
         Ok(()) => log(
            Level::Info,
            &format!("guild_delete: confirmation dialog opened (guild_id={guild_id})"),
         ),
         Err(err) => {
            log(
               Level::Warn,
               &format!("guild_delete: dialog unavailable ({err}); not deleting (guild_id={guild_id})"),
            );
            toast("Delete failed: confirmation dialog unavailable");
         },
      }
   } else {
      log(
         Level::Info,
         &format!("guild_delete: deleting immediately (guild_id={guild_id})"),
      );
      defer(DELETE_GUILD_TAG, guild_id);
   }
   Ok(())
}

async fn delete_guild(guild_id: u64) {
   if !IN_FLIGHT.with_borrow_mut(|set| set.insert(guild_id)) {
      log(
         Level::Warn,
         &format!("guild_delete: delete already in flight for guild_id={guild_id}"),
      );
      return;
   }
   let result = write_send(Write {
      method: WriteMethod::Delete,
      path:   format!("/guilds/{guild_id}"),
      body:   None,
   })
   .await;
   IN_FLIGHT.with_borrow_mut(|set| {
      set.remove(&guild_id);
   });
   match result {
      Ok(response) if (200..300).contains(&response.status) => {
         log(
            Level::Info,
            &format!(
               "guild_delete: deleted guild_id={guild_id} status={}",
               response.status
            ),
         );
      },
      Ok(response) => {
         log(
            Level::Warn,
            &format!(
               "guild_delete: failed guild_id={guild_id} status={}",
               response.status
            ),
         );
         toast(&format!("Delete failed: HTTP {}", response.status));
      },
      Err(err) => {
         log(
            Level::Warn,
            &format!("guild_delete: request failed guild_id={guild_id} error={err:?}"),
         );
         toast("Delete failed: request error");
      },
   }
}

struct AlwaysTrust;

#[sunbird_sdk::plugin(
   platform: "windows-x86_64",
   grants: [native, discord_write],
   settings: Options,
   description: "Removes the annoying untrusted domain and suspicious file popup",
   version: "0.3.0",
   author: "zt, Trwy"
)]
impl Plugin for AlwaysTrust {
   async fn init() -> Result<(), String> {
      match native::load(NATIVE_DLL_URL.to_owned(), NATIVE_DLL_SHA256.to_owned()).await {
         Ok(library) => {
            NATIVE_LIB.with(|slot| slot.set(Some(library)));
            log(
               Level::Info,
               &format!("native bridge loaded (library {library})"),
            );
            push_options(library, policy_of(&Options::load()));
            if let Ok(Some(reply)) = native::call(library, "always_trust_status", &[]) {
               log(
                  Level::Info,
                  &format!("native status: {}", String::from_utf8_lossy(&reply)),
               );
            }
            defer(POLL_TAG, 0);
         },
         Err(err) => log(
            Level::Warn,
            &format!("native bridge unavailable: {err}; popups and delete safety stay untouched until it loads"),
         ),
      }
      Ok(())
   }

   async fn deferred(tag: u32, id: u64) {
      if tag == DELETE_GUILD_TAG {
         delete_guild(id).await;
         return;
      }
      if tag != POLL_TAG {
         return;
      }
      let Some(library) = NATIVE_LIB.with(Cell::get) else {
         return;
      };
      loop {
         sleep(150).await;
         match native::call(library, "always_trust_poll", &[]) {
            Ok(Some(bytes)) if bytes.is_empty() => {},
            Ok(Some(bytes)) => {
               let text = String::from_utf8_lossy(&bytes);
               for line in text.lines().filter(|line| !line.trim().is_empty()) {
                  if let Err(err) = handle_native_command(line) {
                     log(Level::Warn, &format!("native command rejected: {err}"));
                  }
               }
            },
            Ok(None) => {
               log(Level::Warn, "native poll returned no reply; stopping poll loop");
               return;
            },
            Err(err) => {
               log(
                  Level::Warn,
                  &format!("native poll failed: {err}; stopping poll loop"),
               );
               return;
            },
         }
      }
   }

   async fn ui_event(tag: u32, event: Event, _place: Place) {
      match (tag, event) {
         (DIALOG_CONFIRM_TAG, Event::Press) => {
            let Some(guild_id) = take_delete_dialog() else {
               return;
            };
            log(
               Level::Info,
               &format!("guild_delete: confirmed (guild_id={guild_id})"),
            );
            defer(DELETE_GUILD_TAG, guild_id);
         },
         (DIALOG_CANCEL_TAG, Event::Press) => {
            if let Some(guild_id) = take_delete_dialog() {
               log(
                  Level::Info,
                  &format!("guild_delete: canceled (guild_id={guild_id})"),
               );
            }
         },
         (DIALOG_ROOT_TAG, Event::Dismissed) => {
            if let Some(guild_id) = take_delete_dialog() {
               log(
                  Level::Info,
                  &format!("guild_delete: dismissed (guild_id={guild_id})"),
               );
            }
         },
         _ => {},
      }
   }

   async fn setting_changed(key: OptionsKey, options: Options) {
      let policy = policy_of(&options);
      if let Some(library) = NATIVE_LIB.with(Cell::get) {
         push_options(library, policy);
      }
      let key = match key {
         OptionsKey::Domain => SettingKey::Domain,
         OptionsKey::File => SettingKey::File,
         OptionsKey::NoDeleteSafety => SettingKey::NoDeleteSafety,
         OptionsKey::ConfirmModal => SettingKey::ConfirmModal,
      };
      if policy.needs_restart_for(key) {
         settings::request_restart();
      }
   }
}
