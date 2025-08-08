//! The CLI for `st`.

use crate::{
    config::{prompt_for_configuration, StConfig},
    ctx::StContext,
    errors::{StError, StResult},
    subcommands::Subcommands,
};
use clap::{
    builder::styling::{AnsiColor, Color, Style},
    ArgAction, Parser,
};
use git2::{BranchType, Repository};
use inquire::Select;
use nu_ansi_term::Color::Blue;

const ABOUT: &str = "st is a CLI application for working with stacked PRs locally and on GitHub.";

/// The CLI application for `st`.
#[derive(Parser, Debug, Clone, Eq, PartialEq)]
#[command(about = ABOUT, version, styles = cli_styles(), arg_required_else_help(true))]
pub struct Cli {
    /// Verbosity level (0-4)
    #[arg(short, action = ArgAction::Count)]
    pub v: u8,
    /// The subcommand to run
    #[clap(subcommand)]
    pub subcommand: Subcommands,
}

impl Cli {
    /// Run the CLI application with the given arguments.
    pub async fn run(self) -> StResult<()> {
        // Load the active repository.
        let repo = crate::git::active_repository().ok_or(StError::NotAGitRepository)?;
        let config = Self::load_cfg_or_initialize()?;
        let context = Self::load_ctx_or_initialize(config, &repo)?;
        self.subcommand.run(context).await
    }

    /// Loads the [StConfig]. If the config does not exist or is the default config, prompts
    /// the user to set up the `st` for the first time.
    ///
    /// ## Returns
    /// - `Result<StConfig>` - The global `st` config.
    pub(crate) fn load_cfg_or_initialize() -> StResult<StConfig> {
        // Load the global configuration for `st`, or initialize it if it doesn't exist.
        match StConfig::try_load()? {
            Some(config) if config.validate().is_ok() => Ok(config),
            _ => prompt_for_configuration(None),
        }
    }

    /// Loads the [StContext] for the given [Repository]. If the context does not exist,
    /// prompts the user to set up the repository with `st`.
    ///
    /// ## Takes
    /// - `repo` - The repository to load the context for.
    ///
    /// ## Returns
    /// - `Result<StContext>` - The context for the repository.
    pub(crate) fn load_ctx_or_initialize(
        config: StConfig,
        repo: &Repository,
    ) -> StResult<StContext> {
        // Attempt to load the repository store, or create a new one if it doesn't exist.
        if let Some(ctx) = StContext::try_load(config.clone(), repo)? {
            return Ok(ctx);
        }

        let setup_message = format!(
            "Repo not configured with `{}`. Select the trunk branch for the repository.",
            Blue.paint("st")
        );

        // Ask the user to specify the trunk branch of the repository.
        // The trunk branch must be a local branch.
        let branches = repo
            .branches(Some(BranchType::Local))?
            .map(|b| {
                let (b, _) = b?;
                b.name()?
                    .map(ToOwned::to_owned)
                    .ok_or(StError::BranchUnavailable)
            })
            .collect::<StResult<Vec<_>>>()?;
        let trunk_branch = Select::new(&setup_message, branches).prompt()?;

        // Get available remotes
        let remotes: Vec<String> = repo
            .remotes()?
            .iter()
            .filter_map(|r| r.map(|s| s.to_string()))
            .collect();
        
        if remotes.is_empty() {
            return Err(StError::RemoteNotFound("No remotes configured".to_string()));
        }
        
        let (pr_remote, push_remote) = if remotes.len() == 1 {
            // If there's only one remote, use it for both operations
            println!("Using remote '{}' for both PRs and pushing", Blue.paint(&remotes[0]));
            (remotes[0].clone(), remotes[0].clone())
        } else {
            // Multiple remotes available, ask about the workflow
            let workflow_message = "How do you work with this repository?";
            let workflow_options = vec![
                "Single remote (push and create PRs on the same remote)",
                "Fork model (push to fork, create PRs on upstream)"
            ];
            let workflow = Select::new(workflow_message, workflow_options).prompt()?;
            
            if workflow.contains("Single remote") {
                let remote_message = "Select the remote to use:";
                let selected_remote = Select::new(remote_message, remotes).prompt()?;
                (selected_remote.clone(), selected_remote)
            } else {
                // Fork model
                let pr_remote_message = "Select remote for creating pull requests (upstream):";
                let pr_remote = Select::new(pr_remote_message, remotes.clone()).prompt()?;
                
                let push_remote_message = "Select remote for pushing branches (your fork):";
                let push_remote = Select::new(push_remote_message, remotes).prompt()?;
                
                println!(
                    "Fork model configured: PRs → {}, Push → {}",
                    Blue.paint(&pr_remote),
                    Blue.paint(&push_remote)
                );
                
                (pr_remote, push_remote)
            }
        };

        // Print the welcome message.
        println!(
            "\nSuccessfully set up repository with `{}`. Happy stacking ✨📚\n",
            Blue.paint("st")
        );

        Ok(StContext::fresh(config, repo, trunk_branch, pr_remote, push_remote))
    }
}

/// Styles for the CLI application.
const fn cli_styles() -> clap::builder::Styles {
    clap::builder::Styles::styled()
        .usage(
            Style::new()
                .bold()
                .underline()
                .fg_color(Some(Color::Ansi(AnsiColor::Yellow))),
        )
        .header(
            Style::new()
                .bold()
                .underline()
                .fg_color(Some(Color::Ansi(AnsiColor::Yellow))),
        )
        .literal(Style::new().fg_color(Some(Color::Ansi(AnsiColor::Green))))
        .invalid(
            Style::new()
                .bold()
                .fg_color(Some(Color::Ansi(AnsiColor::Red))),
        )
        .error(
            Style::new()
                .bold()
                .fg_color(Some(Color::Ansi(AnsiColor::Red))),
        )
        .valid(
            Style::new()
                .bold()
                .underline()
                .fg_color(Some(Color::Ansi(AnsiColor::Green))),
        )
        .placeholder(Style::new().fg_color(Some(Color::Ansi(AnsiColor::White))))
}
