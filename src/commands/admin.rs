use super::{common, Runtime};
use crate::{cli::GlobalArgs, error::CliError, models::Session, output::Printer};
use clap::{Subcommand, ValueEnum};

#[derive(Debug, Subcommand)]
pub enum OrgCommand {
    Show,
    List,
    CheckSlug {
        slug: String,
        #[arg(long)]
        exclude_org_id: Option<uuid::Uuid>,
    },
    Create {
        #[arg(long)]
        name: String,
        #[arg(long)]
        slug: Option<String>,
    },
    Update {
        organization_id: uuid::Uuid,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        slug: Option<String>,
    },
    Delete {
        organization_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
    Members {
        organization_id: uuid::Uuid,
    },
    Invite {
        organization_id: uuid::Uuid,
        #[arg(long)]
        email: String,
        #[arg(long, value_enum, default_value_t = OrgRole::Developer)]
        role: OrgRole,
    },
    Invitations {
        organization_id: uuid::Uuid,
    },
    CancelInvitation {
        organization_id: uuid::Uuid,
        invitation_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
    RemoveMember {
        organization_id: uuid::Uuid,
        user_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
    SetRole {
        organization_id: uuid::Uuid,
        user_id: uuid::Uuid,
        #[arg(value_enum)]
        role: OrgRole,
    },
    Leave {
        organization_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
    PendingInvitations,
    AcceptInvitation {
        token: String,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum OrgRole {
    Viewer,
    Developer,
    Admin,
    Owner,
}

impl OrgRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Developer => "developer",
            Self::Admin => "admin",
            Self::Owner => "owner",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum ApiKeysCommand {
    List {
        #[arg(long, default_value_t = 1)]
        page: u64,
        #[arg(long, default_value_t = 50)]
        limit: u64,
    },
    Create {
        #[arg(long)]
        name: String,
        #[arg(long)]
        org_id: Option<uuid::Uuid>,
        #[arg(long, value_enum, default_value_t = KeyPermission::Read)]
        permissions: KeyPermission,
    },
    Revoke {
        key_id: uuid::Uuid,
    },
    Reactivate {
        key_id: uuid::Uuid,
    },
    Delete {
        key_id: uuid::Uuid,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum KeyPermission {
    Read,
    Readwrite,
}

impl KeyPermission {
    fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Readwrite => "readwrite",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum BillingCommand {
    Show {
        organization_id: uuid::Uuid,
    },
    Invoices {
        organization_id: uuid::Uuid,
    },
    Subscribe {
        organization_id: uuid::Uuid,
        #[arg(long)]
        payment_method_id: String,
        #[arg(long)]
        tier: String,
        #[arg(long)]
        yearly: bool,
        #[arg(long)]
        billing_email: Option<String>,
    },
    ChangeTier {
        organization_id: uuid::Uuid,
        #[arg(long)]
        tier: String,
        #[arg(long)]
        yearly: bool,
    },
    Cancel {
        organization_id: uuid::Uuid,
        #[arg(long)]
        reason: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    Reactivate {
        organization_id: uuid::Uuid,
    },
    Portal {
        organization_id: uuid::Uuid,
        #[arg(long)]
        return_url: String,
    },
    AddPaymentMethod {
        organization_id: uuid::Uuid,
        #[arg(long)]
        payment_method_id: String,
    },
    RemovePaymentMethod {
        organization_id: uuid::Uuid,
        payment_method_id: String,
        #[arg(long)]
        yes: bool,
    },
    CreditPacks {
        organization_id: uuid::Uuid,
    },
    PurchaseCredits {
        organization_id: uuid::Uuid,
        #[arg(long)]
        payment_method_id: String,
        #[arg(long)]
        pack_hours: u64,
    },
}

pub async fn run_org(global: GlobalArgs, command: OrgCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        OrgCommand::Show => {
            let session: Session = client.get("/cli/session", &[]).await?;
            print_value(&printer, &session)
        }
        OrgCommand::List => get(&client, &printer, "/organizations").await,
        OrgCommand::CheckSlug {
            slug,
            exclude_org_id,
        } => {
            let mut query = vec![("slug".to_string(), slug)];
            if let Some(id) = exclude_org_id {
                query.push(("exclude_org_id".to_string(), id.to_string()));
            }
            let value: serde_json::Value = client.get("/organizations/check-slug", &query).await?;
            print_value(&printer, &value)
        }
        OrgCommand::Create { name, slug } => {
            let name = common::validate_name(&name)?;
            let slug = slug.unwrap_or_else(|| {
                let base: String = name
                    .chars()
                    .map(|character| {
                        if character.is_ascii_alphanumeric() {
                            character.to_ascii_lowercase()
                        } else {
                            '-'
                        }
                    })
                    .collect();
                format!(
                    "{}-{}",
                    base.trim_matches('-'),
                    &uuid::Uuid::new_v4().simple().to_string()[..8]
                )
            });
            post(
                &client,
                &printer,
                "/organizations",
                serde_json::json!({"name": name, "slug": slug}),
            )
            .await
        }
        OrgCommand::Update {
            organization_id,
            name,
            slug,
        } => {
            if name.is_none() && slug.is_none() {
                return Err(CliError::usage("provide --name or --slug"));
            }
            let name = name.map(|name| common::validate_name(&name)).transpose()?;
            let value: serde_json::Value = client
                .patch(
                    &format!("/organizations/{organization_id}"),
                    serde_json::json!({"name": name, "slug": slug}),
                )
                .await?;
            print_value(&printer, &value)
        }
        OrgCommand::Delete {
            organization_id,
            yes,
        } => {
            common::confirm(
                &runtime,
                yes,
                &format!("Delete organization {organization_id}?"),
            )?;
            client
                .delete(&format!("/organizations/{organization_id}"))
                .await?;
            printer.message("Deleted organization.");
            Ok(())
        }
        OrgCommand::Members { organization_id } => {
            get(
                &client,
                &printer,
                &format!("/organizations/{organization_id}/members"),
            )
            .await
        }
        OrgCommand::Invite {
            organization_id,
            email,
            role,
        } => {
            post(
                &client,
                &printer,
                &format!("/organizations/{organization_id}/invitations"),
                serde_json::json!({"email": email, "role": role.as_str()}),
            )
            .await
        }
        OrgCommand::Invitations { organization_id } => {
            get(
                &client,
                &printer,
                &format!("/organizations/{organization_id}/invitations"),
            )
            .await
        }
        OrgCommand::CancelInvitation {
            organization_id,
            invitation_id,
            yes,
        } => {
            common::confirm(&runtime, yes, "Cancel this invitation?")?;
            client
                .delete(&format!(
                    "/organizations/{organization_id}/invitations/{invitation_id}"
                ))
                .await?;
            printer.message("Cancelled invitation.");
            Ok(())
        }
        OrgCommand::RemoveMember {
            organization_id,
            user_id,
            yes,
        } => {
            common::confirm(&runtime, yes, &format!("Remove member {user_id}?"))?;
            client
                .delete(&format!(
                    "/organizations/{organization_id}/members/{user_id}"
                ))
                .await?;
            printer.message("Removed organization member.");
            Ok(())
        }
        OrgCommand::SetRole {
            organization_id,
            user_id,
            role,
        } => {
            client
                .put_empty(
                    &format!("/organizations/{organization_id}/members/{user_id}"),
                    serde_json::json!({"role": role.as_str()}),
                )
                .await?;
            printer.message("Updated organization member role.");
            Ok(())
        }
        OrgCommand::Leave {
            organization_id,
            yes,
        } => {
            common::confirm(&runtime, yes, "Leave this organization?")?;
            client
                .delete(&format!("/organizations/{organization_id}/members/me"))
                .await?;
            printer.message("Left organization.");
            Ok(())
        }
        OrgCommand::PendingInvitations => get(&client, &printer, "/invitations/pending").await,
        OrgCommand::AcceptInvitation { token } => {
            post(
                &client,
                &printer,
                &format!("/invitations/{token}/accept"),
                serde_json::json!({}),
            )
            .await
        }
    }
}

pub async fn run_keys(global: GlobalArgs, command: ApiKeysCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        ApiKeysCommand::List { page, limit } => {
            common::validate_pagination(page, limit)?;
            let query = [
                ("page".to_string(), page.to_string()),
                ("limit".to_string(), limit.to_string()),
            ];
            let value: serde_json::Value = client.get("/user/keys", &query).await?;
            print_value(&printer, &value)
        }
        ApiKeysCommand::Create {
            name,
            org_id,
            permissions,
        } => {
            let name = common::validate_name(&name)?;
            post(&client, &printer, "/user/keys", serde_json::json!({"name": name, "org_id": org_id, "permissions": permissions.as_str()})).await
        }
        ApiKeysCommand::Revoke { key_id } => {
            client
                .post_empty(
                    &format!("/user/keys/{key_id}/revoke"),
                    serde_json::json!({}),
                )
                .await?;
            printer.message("Revoked API key.");
            Ok(())
        }
        ApiKeysCommand::Reactivate { key_id } => {
            client
                .post_empty(
                    &format!("/user/keys/{key_id}/reactivate"),
                    serde_json::json!({}),
                )
                .await?;
            printer.message("Reactivated API key.");
            Ok(())
        }
        ApiKeysCommand::Delete { key_id, yes } => {
            common::confirm(&runtime, yes, "Permanently delete this API key?")?;
            client.delete(&format!("/user/keys/{key_id}")).await?;
            printer.message("Deleted API key.");
            Ok(())
        }
    }
}

pub async fn run_billing(global: GlobalArgs, command: BillingCommand) -> Result<(), CliError> {
    let runtime = Runtime::load(global)?;
    let client = runtime.client()?;
    let printer = Printer::new(runtime.output, runtime.global.quiet);
    match command {
        BillingCommand::Show { organization_id } => get(&client, &printer, &format!("/organizations/{organization_id}/billing")).await,
        BillingCommand::Invoices { organization_id } => get(&client, &printer, &format!("/organizations/{organization_id}/invoices")).await,
        BillingCommand::Subscribe { organization_id, payment_method_id, tier, yearly, billing_email } => {
            post(&client, &printer, &format!("/organizations/{organization_id}/subscribe"), serde_json::json!({"payment_method_id": payment_method_id, "tier": tier, "yearly": yearly, "billing_email": billing_email})).await
        }
        BillingCommand::ChangeTier { organization_id, tier, yearly } => {
            post(&client, &printer, &format!("/organizations/{organization_id}/change-tier"), serde_json::json!({"tier": tier, "yearly": yearly})).await
        }
        BillingCommand::Cancel { organization_id, reason, yes } => {
            common::confirm(&runtime, yes, "Cancel this subscription at period end?")?;
            post(&client, &printer, &format!("/organizations/{organization_id}/cancel"), serde_json::json!({"reason": reason})).await
        }
        BillingCommand::Reactivate { organization_id } => post(&client, &printer, &format!("/organizations/{organization_id}/reactivate"), serde_json::json!({})).await,
        BillingCommand::Portal { organization_id, return_url } => post(&client, &printer, &format!("/organizations/{organization_id}/portal"), serde_json::json!({"return_url": return_url})).await,
        BillingCommand::AddPaymentMethod { organization_id, payment_method_id } => {
            client.post_empty(&format!("/organizations/{organization_id}/payment-methods"), serde_json::json!({"payment_method_id": payment_method_id})).await?;
            printer.message("Added payment method.");
            Ok(())
        }
        BillingCommand::RemovePaymentMethod { organization_id, payment_method_id, yes } => {
            common::confirm(&runtime, yes, "Remove this payment method?")?;
            client.delete(&format!("/organizations/{organization_id}/payment-methods/{payment_method_id}")).await?;
            printer.message("Removed payment method.");
            Ok(())
        }
        BillingCommand::CreditPacks { organization_id } => get(&client, &printer, &format!("/organizations/{organization_id}/credits/packs")).await,
        BillingCommand::PurchaseCredits { organization_id, payment_method_id, pack_hours } => {
            if pack_hours == 0 {
                return Err(CliError::usage("--pack-hours must be greater than zero"));
            }
            post(&client, &printer, &format!("/organizations/{organization_id}/credits/purchase"), serde_json::json!({"payment_method_id": payment_method_id, "pack_hours": pack_hours})).await
        }
    }
}

async fn get(
    client: &crate::client::ApiClient,
    printer: &Printer,
    path: &str,
) -> Result<(), CliError> {
    let value: serde_json::Value = client.get(path, &[]).await?;
    print_value(printer, &value)
}

async fn post(
    client: &crate::client::ApiClient,
    printer: &Printer,
    path: &str,
    body: serde_json::Value,
) -> Result<(), CliError> {
    let value: serde_json::Value = client.post(path, body).await?;
    print_value(printer, &value)
}

fn print_value<T: serde::Serialize>(printer: &Printer, value: &T) -> Result<(), CliError> {
    let display = serde_json::to_string_pretty(value)?;
    printer.print(value, || {
        let mut table = Printer::table();
        table.add_row([display]);
        table
    })
}
