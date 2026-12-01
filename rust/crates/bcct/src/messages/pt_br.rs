use crate::launch::TELEGRAM_COMMAND;
use crate::package::{INSTALL_SCRIPT_POSIX, INSTALL_SCRIPT_WINDOWS, SETUP_COMMAND};
use crate::setup_run::SET_FLAG;
use crate::update::UPDATE_COMMAND;

use super::{
    BcctChoices, BcctHints, ChangeKinds, ChannelNames, FailureCopy, FixTexts, HealthDetail,
    HealthGroupTitles, HealthLabels, HookReasons, Messages, PairingChoices, PythonEnvFailed,
    QuietPresets, SettingHints, SettingsKeys, StatuslineChoiceHints, StatuslineChoices,
    StatuslineDetail, StatuslineOursChoices, StatuslineOursHints, StepLabels, StepTitles,
    StopFailureTexts, TranscriptionModels, UpdateTexts, format_delay,
};

const WEEKDAYS: [&str; 7] = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"];
const SINGULAR_HOUR: u32 = 1;

fn portuguese_weekday(weekday: u32) -> String {
    usize::try_from(weekday)
        .ok()
        .and_then(|index| WEEKDAYS.get(index))
        .map_or_else(|| weekday.to_string(), |name| (*name).to_owned())
}

fn portuguese_at(hour: u32) -> &'static str {
    if hour == SINGULAR_HOUR { "à" } else { "às" }
}

pub(super) const MESSAGES: Messages = Messages {
    status_main: "(Principal)",
    status_secondary: "(Secundário)",
    status_connected: |role| format!("📱 {role} Telegram conectado"),
    status_down: |role| format!("📱 {role} Telegram fora"),
    status_down_here: |role| format!("📱 {role} Telegram fora · digite /mcp reconnect all"),
    status_connecting: |role| format!("📱 {role} Telegram conectando…"),
    step_labels: StepLabels {
        token: "token do bot",
        pairing: "pareamento",
    },
    step_titles: StepTitles {
        language: "Language / Idioma",
        plugin: "Plugins",
        token: "Token do bot",
        pairing: "Pareamento",
        delay: "Tempo de espera",
        reminder: "Lembrete",
        quiet_hours: "Silêncio",
        transcription: "Transcrição de áudio",
        inbox: "Arquivos recebidos",
        visuals: "Ilustrações no Telegram",
        statusline: "Statusline",
        path: "Comando bcct no terminal",
        health: "Verificação final",
    },
    health_has_failures: |command| {
        format!(
            "Algumas verificações falharam. Corrija o que está com ✘ e rode '{command}' de novo."
        )
    },
    not_configured: |missing, command| {
        format!(
            "O '{TELEGRAM_COMMAND}' ainda não está configurado. Falta:\n  • {missing}\nRode '{command}' antes."
        )
    },
    already_running: |pid| {
        format!(
            "Já existe uma instância do '{TELEGRAM_COMMAND}' aberta (bot no processo {pid}). Feche-a antes de abrir outra."
        )
    },
    unknown_steps: |unknown, all| {
        format!(
            "Etapa desconhecida:\n  • {unknown}\nUse uma ou mais destas (sem nenhuma, roda todas):\n  • {all}"
        )
    },
    network_failure: |method| format!("Falha de rede ao chamar o Telegram ({method})."),
    telegram_refused: |method, description| {
        format!("O Telegram recusou {method}:\n  • {description}")
    },
    no_description: "sem descrição",
    failed: |description| format!("Falhou:\n  • {description}"),
    yes_no_hint: |default_yes| format!("(s/n) [padrão: {}]", if default_yes { "s" } else { "n" }),
    default_hint: |value| format!("[padrão: {value}]"),
    language_default_hint: |value| format!("[default / padrão: {value}]"),
    select_hint: "↑/↓ para escolher · Enter para confirmar",
    back_hint: "← ou Esc volta",
    back_label: "← Voltar",
    yes: "Sim",
    no: "Não",
    custom: "Customizado",
    recommended: "Recomendado",
    previous_choice: "escolhido anteriormente",
    invalid_answer: |value, hint| format!("'{value}' não vale. Use:\n  • {hint}"),
    enter_keeps_default: "Confirmar (Enter) vazio confirma o padrão ou mantém a configuração existente.",
    cancelled: "Cancelado.",
    aborted: "Interrompido com Ctrl+D",
    exit_prompt: "Sair do setup?",
    continue_setup: "Continuar de onde parou",
    exit_setup: "Sair",
    interrupted: "Setup interrompido.",
    nothing_changed: "Nada foi alterado.",
    done_so_far: |changes| format!("Até aqui o setup:\n  • {changes}"),
    undo_prompt: "Desfazer o que o setup fez?",
    undo_all: "Desfazer tudo",
    keep_done: "Manter como está",
    undone: "Tudo o que o setup fez foi desfeito.",
    undo_left: |changes| format!("Não foi possível desfazer:\n  • {changes}"),
    kept_done: |command| format!("Mantido. Rode '{command}' para continuar depois."),
    changed_setting: |label, before, after| format!("{label}: {before} → {after}"),
    not_set: "não definido",
    rule_on: "ativada",
    rule_off: "desativada",
    plugin_on: "ativado",
    plugin_off: "desativado",
    plugin_setting: |plugin_id| format!("plugin '{plugin_id}'"),
    undoing: |change| format!("Desfazendo: {change}…"),
    undone_item: |change| format!("Desfeito:\n  • {change}"),
    settings_keys: SettingsKeys {
        status_line: "statusline",
        permissions: "regra de segurança do arquivo do token",
        enabled_plugins: "plugins ativados",
    },
    change_kinds: ChangeKinds {
        file_created: |target| format!("criou {target}"),
        file_changed: |target| format!("alterou {target}"),
        dir_created: |target| format!("criou a pasta {target}"),
        marketplace_added: |target| format!("registrou o marketplace '{target}'"),
        plugin_installed: |target| format!("instalou o plugin '{target}'"),
        plugin_removed: |target| format!("removeu o plugin '{target}'"),
        tool_installed: |target| {
            format!("instalou {target}, que continua instalado (remova à mão se quiser)")
        },
        user_path_changed: |target| format!("alterou o PATH do usuário no Windows ({target})"),
    },
    tools_declined: |tools| format!("Nada foi instalado; {tools} continua faltando no PATH."),
    invalid_setting: |step, value, hint| {
        format!("'{value}' não vale para {SET_FLAG} {step}. Use:\n  • {hint}\nNada foi alterado.")
    },
    setting_hints: SettingHints {
        language: "en-us ou pt-br",
        delay: "os minutos, 0 ou mais (por exemplo 3, ou 0 para na hora)",
        delays: "perguntas/permissões/aviso de espera em minutos, 0 ou mais (por exemplo 0/4/4), ou off",
        reminder: "os minutos, 0 ou mais (por exemplo 3, ou 0 para na hora)",
        quiet_hours: "HH:MM-HH:MM (por exemplo 22:00-08:00) ou off",
        transcription: "base, small, medium ou off",
        inbox: "os dias, maiores que 0, ou off",
        visuals: "off, prints ou video",
        visual_review: "on ou off",
        statusline: "on, after, replace, custom ou off",
    },
    inbox_question: "Dias para manter as fotos e arquivos recebidos pelo Telegram antes de apagar",
    inbox_days_label: |days| format!("{days} dia(s)"),
    inbox_forever_label: "Nunca apagar",
    inbox_custom_prompt: "Dias (maior que 0): ",
    inbox_custom_hint: "um número inteiro de dias maior que 0",
    inbox_saved: |retention, file| {
        format!("Arquivos recebidos:\n  • {retention}\nSalvo em {file}.")
    },
    inbox_kept: |retention| format!("Arquivos recebidos mantidos:\n  • {retention}"),
    visuals_question: "Gastam mais tokens: o Claude tira prints e grava vídeo.",
    visuals_labels: [
        "Desligadas",
        "Só prints (hoje × proposta, área em vermelho)",
        "Prints e vídeo de transição",
    ],
    visuals_names: ["desligadas", "só prints", "prints e vídeo"],
    visual_review_question: "Revisão antes de enviar",
    visual_review_labels: [
        "Claude confere cada imagem antes de enviar (mais tokens)",
        "Envia direto",
    ],
    visual_review_names: ["com revisão", "envio direto"],
    visuals_saved: |summary, file| {
        format!("Ilustrações no Telegram:\n  • {summary}\nSalvo em {file}.")
    },
    visuals_kept: |summary| format!("Ilustrações no Telegram mantidas:\n  • {summary}"),
    visual_review_saved: |summary, file| {
        format!("Revisão antes de enviar:\n  • {summary}\nSalva em {file}.")
    },
    visual_review_kept: |summary| format!("Revisão antes de enviar mantida:\n  • {summary}"),
    chromium_missing_warning: concat!(
        "Falta o Chromium do Playwright: instale com '",
        crate::chromium_install_command!(),
        "'."
    ),
    ffmpeg_missing_warning: concat!(
        "Falta o ffmpeg para o vídeo: instale com ",
        crate::ffmpeg_install_commands!("ou"),
        "."
    ),
    language_kept: |locale| format!("Idioma mantido:\n  • {locale}"),
    delay_kept: |minutes| format!("Tempo de espera mantido:\n  • {}", format_delay(minutes)),
    reminder_kept: |minutes| format!("Tempo do lembrete mantido:\n  • {}", format_delay(minutes)),
    quiet_kept: |value| format!("Silêncio mantido:\n  • {value}"),
    transcription_model_kept: |model| {
        format!("Transcrição local mantida com o modelo {model}, já instalado.")
    },
    transcription_kept_off: "Transcrição local continua desligada.",
    transcription_switched: |model| {
        format!("Transcrição local ligada com o modelo {model}, já instalado.")
    },
    remove_models_question: "Quais modelos de transcrição desinstalar?",
    remove_models_keep: "Nenhum (manter como está)",
    remove_models_all: |models| format!("Todos ({models})"),
    remove_model: |model| format!("Só o modelo {model}"),
    model_in_use: "em uso",
    model_used_until_now: "usado até agora",
    transcription_uninstall: "Desinstalar",
    transcription_installed_heading: "Instalados:",
    transcription_available_heading: "Para baixar:",
    models_removed: |models| format!("Modelos de transcrição removidos:\n  • {models}"),
    inbox_days: |days| format!("apagados depois de {days} dia(s)"),
    inbox_forever: "mantidos para sempre",
    not_settable: |step, steps| {
        format!(
            "'{step}' não muda pelo {SET_FLAG}, só {steps}. Token, pareamento e plugins passam pelo '{SETUP_COMMAND}' no seu próprio terminal."
        )
    },
    unknown_health_groups: |groups, valid| {
        format!("Grupo desconhecido:\n  • {groups}\nUse all, ou um ou mais destes:\n  • {valid}")
    },
    health_group_titles: HealthGroupTitles {
        install: "Instalação",
        telegram: "Telegram",
        security: "Segurança",
        extras: "Extras",
    },
    health_labels: HealthLabels {
        user: "Execução como root",
        claude: "claude",
        bun: "bun",
        git: "Git",
        plugins: "Plugins",
        shell: "Shell",
        path: "bcct no PATH",
        token: "Token do bot",
        groups: "Grupos",
        pairing: "Pareamento",
        polling: "Conexão",
        protection: "Proteção do token",
        config: "Configurações",
        transcription: "Transcrição",
        mermaid: "Mermaid (mmdc)",
        chromium: "Chromium (prints)",
        ffmpeg: "ffmpeg (vídeo)",
        statusline: "Statusline",
        launcher: "Launcher",
        version: "Versão",
        app_dir: "Pasta do app",
        hooks: "Hooks",
    },
    health_detail: HealthDetail {
        found: "encontrado",
        missing: "não encontrado",
        git_missing: "não instalado. O Claude Code precisa dele para baixar e atualizar os plugins.",
        installed: "instalados",
        not_installed: |ids| format!("faltam {ids}. Rode '{SETUP_COMMAND} plugin'."),
        loaded_in: |file| format!("carregado por {file}"),
        not_loaded: |file| format!("não carregado por {file}. Rode '{SETUP_COMMAND} plugin'."),
        path_on: str::to_owned,
        path_pending: |file| format!("ligado em {file}; vale nos terminais novos"),
        path_off: concat!(
            "fora (opcional). Rode '",
            crate::setup_command!(),
            " path'."
        ),
        bot: |username| format!("@{username}"),
        no_token: concat!(
            "sem token. Rode '",
            crate::setup_command!(),
            " token' no seu próprio terminal."
        ),
        paired: |account| format!("pareado com uma conta ({account})"),
        not_paired: concat!("não pareado. Rode '", crate::setup_command!(), " pairing'."),
        not_allowlist: |policy| {
            format!(
                "o dmPolicy é {policy}, e quem escreve para o bot recebe um código de pareamento. Rode '{SETUP_COMMAND} pairing'."
            )
        },
        pending_pairings: |count| {
            format!(
                "{count} pareamento(s) pendente(s) no access.json. Rode '{SETUP_COMMAND} pairing'."
            )
        },
        groups_allowed: |count| {
            format!("{count} grupo(s) podem falar com o bot. Rode '{SETUP_COMMAND} pairing'.")
        },
        groups_off: "o bot não entra em grupos",
        groups_unknown: "precisa de um token de bot válido",
        regular_user: "não, roda como usuário comum (o recomendado)",
        root: "rodando como root; use um usuário comum, para o Claude não poder mexer na máquina inteira",
        connected: "conectado",
        not_open: concat!("o '", crate::telegram_command!(), "' não está aberto"),
        connecting: concat!(
            "conectando; o '",
            crate::telegram_command!(),
            "' acabou de abrir"
        ),
        down: concat!(
            "o bot parou de receber mensagens; reabra o '",
            crate::telegram_command!(),
            "'"
        ),
        down_here: "o servidor do canal não está rodando nesta instância; digite /mcp reconnect all",
        protected: "o Claude não consegue ler o token do bot",
        unprotected: |command| format!("o Claude consegue ler o token do bot. Rode '{command}'."),
        valid: "válidas",
        invalid: |file| format!("{file} não é um JSON válido"),
        off: "desligado",
        model: |model| format!("modelo {model}"),
        broken: |command| format!("o ambiente Python não funciona. Rode '{command}'."),
        chromium_missing: concat!(
            "não encontrado. Rode '",
            crate::chromium_install_command!(),
            "'."
        ),
        ffmpeg_missing: concat!(
            "não encontrado. Instale com ",
            crate::ffmpeg_install_commands!("ou"),
            "."
        ),
        statusline: StatuslineDetail {
            ours: "indicador do Telegram ligado",
            ours_after: "indicador do Telegram depois da sua statusline",
            other: "outra statusline, sem o indicador",
            none: "sem statusline",
            custom: "a sua, com o indicador que o Claude juntou",
            custom_pending: concat!(
                "o Claude junta o indicador à sua no próximo '",
                crate::telegram_command!(),
                "'"
            ),
        },
        shell_commented: |rc| {
            format!("a linha de {rc} está comentada. Rode '{SETUP_COMMAND} plugin'.")
        },
        shell_script_missing: |rc, script| {
            format!("{rc} carrega {script}, que não existe. Rode '{SETUP_COMMAND} plugin'.")
        },
        shell_script_outdated: |script| {
            format!("{script} está desatualizado. Rode '{SETUP_COMMAND} plugin'.")
        },
        launcher_active: |version, channel| format!("versão {version} ativa ({channel})"),
        launcher_missing: |folder| {
            format!(
                "sem launcher em {folder}. Rode '{SETUP_COMMAND}' ou a instalação nativa da Release ({INSTALL_SCRIPT_POSIX} ou {INSTALL_SCRIPT_WINDOWS})."
            )
        },
        launcher_no_version: concat!(
            "o launcher não tem versão ativa. Rode '",
            crate::setup_command!(),
            "'."
        ),
        version_same: |version| format!("binário e plugins na {version}"),
        version_differs: |plugin, binary| {
            format!("o plugin está na {plugin} e o binário na {binary}. Rode '{UPDATE_COMMAND}'.")
        },
        version_unknown: "sem como comparar (veja Launcher e Plugins)",
        app_writable: "gravável",
        app_no_permission: |folder| {
            format!(
                "não dá para gravar em {folder} (sem permissão de escrita). Rode 'chmod u+rwx {folder}'."
            )
        },
        app_other_owner: |folder, user| {
            format!("{folder} é de outro usuário. Rode 'sudo chown -R {user} {folder}'.")
        },
        app_blocked: |folder, reason| {
            format!(
                "não dá para gravar em {folder} ({reason}). Libere espaço ou monte o disco com escrita."
            )
        },
        no_hook_failures: "sem falhas recentes",
        hook_write_failed: |event, file, reason| {
            format!("o hook {event} não conseguiu gravar {file} ({reason})")
        },
        hook_failed_often: |event, count, reason| {
            format!("o hook {event} falhou {count} vezes em 24 h ({reason})")
        },
        no_home: "a variável HOME não está definida; não dá para achar o rc do shell.",
        bot_answer_unexpected: "o Telegram respondeu ao getMe sem os dados do bot. Tente de novo daqui a pouco.",
        deny_not_a_list: |settings| {
            format!(
                "o permissions.deny de {settings} não é uma lista. Corrija o arquivo e rode '{SETUP_COMMAND} token'."
            )
        },
    },
    install_tool_prompt: |tool, command| {
        format!(
            "O '{tool}' não está instalado. Instalar agora com o instalador do próprio projeto ({command})?"
        )
    },
    tool_installed: |tool, bin_dir| {
        format!(
            "'{tool}' instalado em {bin_dir}. Depois abra um terminal novo para o shell encontrá-lo."
        )
    },
    install_failed: |tool| format!("O instalador do '{tool}' falhou; nada mais foi alterado."),
    tool_still_missing: |tool, bin_dir| {
        format!(
            "O '{tool}' foi instalado mas não está em {bin_dir}; confira a saída do instalador."
        )
    },
    bcct_prompt: "(opcional) Adicionar também ao Claude Code os comandos /bcct: (etapas do setup e health de dentro da sessão)?",
    bcct_installed_question: "(opcional) Os comandos /bcct: já estão no Claude Code. O que fazer com eles?",
    bcct_choices: BcctChoices {
        keep: "Manter",
        remove: "Remover",
    },
    bcct_hints: BcctHints {
        keep: "nada muda",
        remove: "os comandos /bcct: deixam o Claude Code; o setup continua no terminal",
    },
    plugins_checked: "Conferido:",
    required_plugins: |installed, total| {
        format!("{installed} de {total} plugins obrigatórios instalados")
    },
    optional_plugins: |installed, total| {
        format!("{installed} de {total} plugin opcional instalado")
    },
    marketplace_found: "Marketplace registrado",
    marketplace_missing: "Marketplace ainda não registrado",
    plan_header: "Para concluir esta etapa, o setup precisa:",
    plan_marketplace: |name| format!("registrar o marketplace '{name}' do GitHub"),
    plan_plugin: |id| format!("instalar o plugin '{id}' para o seu usuário"),
    plan_shell_line: |file| {
        format!("acrescentar em {file} a linha que carrega o '{TELEGRAM_COMMAND}'")
    },
    plan_prompt: "Seguir com a instalação?",
    nothing_installed: "Nada foi instalado.",
    by_hand: "Para fazer à mão, rode:",
    marketplace_added: |name| format!("Marketplace '{name}' registrado."),
    plugins_checking: "Conferindo o marketplace e os plugins instalados…",
    marketplace_adding: |name| format!("Registrando o marketplace '{name}'…"),
    plugin_installing: |id| format!("Instalando o plugin '{id}'…"),
    plugin_removing: |id| format!("Removendo o plugin '{id}'…"),
    plugin_enabling: |id| format!("Ativando '{id}' em todas as instâncias…"),
    plugin_disabling: |id| format!("Desativando '{id}' fora do '{TELEGRAM_COMMAND}'…"),
    plugin_added: |id| format!("Plugin '{id}' instalado para o seu usuário."),
    marketplace_registered: |name| format!("Marketplace '{name}' já registrado."),
    plugin_installed: |id| format!("Plugin '{id}' já instalado."),
    plugin_disabled_outside: |id| format!("Plugin '{id}' desativado fora do '{TELEGRAM_COMMAND}'."),
    plugin_enabled: |id| format!("Plugin '{id}' ativado em todas as instâncias."),
    plugin_already_disabled_outside: |id| {
        format!("Plugin '{id}' já desativado fora do '{TELEGRAM_COMMAND}'.")
    },
    plugin_already_enabled: |id| format!("Plugin '{id}' já ativado em todas as instâncias."),
    rc_already_loads: |rc_file| format!("{rc_file} já carrega o '{TELEGRAM_COMMAND}'."),
    rc_now_loads: |rc_file| format!("{rc_file} passou a carregar o '{TELEGRAM_COMMAND}'."),
    shell_unsupported: |shell, line| {
        format!(
            "O shell {shell} não carrega o '{TELEGRAM_COMMAND}'. Carregue esta linha no bash ou no zsh:\n  {line}"
        )
    },
    rc_no_longer_loads: |rc_file| format!("{rc_file} não carrega mais o '{TELEGRAM_COMMAND}'."),
    statusline_removed: |file| format!("Statusline do Telegram removida de {file}."),
    env_rule_removed: |file| {
        format!("Regra que impedia o Claude de ler o token do bot removida de {file}.")
    },
    env_protected: |env_file, settings_file| {
        format!(
            "Adicionada regra de segurança:\n  • o Claude Code não pode ler {env_file}, o arquivo com o token do bot (regra deny em {settings_file})"
        )
    },
    env_already_protected: |env_file, settings_file| {
        format!(
            "Regra de segurança já ativa:\n  • o Claude Code não pode ler {env_file} (regra deny em {settings_file})"
        )
    },
    plugin_removed: |plugin_id| format!("Plugin '{plugin_id}' removido."),
    plugin_not_removed: |plugin_id| {
        format!(
            "Não foi possível remover o plugin '{plugin_id}'. Para fazer à mão, rode:\n  claude plugin uninstall {plugin_id} --scope user"
        )
    },
    plugin_not_installed: |plugin_id| format!("Plugin '{plugin_id}' não estava instalado."),
    marketplace_removed: |name| format!("Marketplace '{name}' removido."),
    marketplace_not_removed: |name| {
        format!(
            "Não foi possível remover o marketplace '{name}'. Para fazer à mão, rode:\n  claude plugin marketplace remove {name}"
        )
    },
    marketplace_not_registered: |name| format!("Marketplace '{name}' não estava registrado."),
    claude_missing_for_uninstall: |commands| {
        format!("O 'claude' não está no PATH. Para remover os plugins depois, rode:\n{commands}")
    },
    close_instance_before_uninstall: concat!(
        "Feche o '",
        crate::telegram_command!(),
        "' antes de desinstalar; nada foi alterado."
    ),
    transcription_found: |paths| format!("Transcrição local instalada pelo setup:\n  • {paths}"),
    delete_transcription_prompt: "Remover a transcrição local (ambiente Python e modelos baixados)?",
    transcription_removed: "Transcrição local removida.",
    transcription_kept: "Transcrição local mantida.",
    delete_mermaid_prompt: "Remover também o mermaid-cli (mmdc), que gera as imagens dos fluxos? Ele não foi instalado pelo setup e outras ferramentas podem usá-lo.",
    mermaid_removed: "mermaid-cli removido.",
    mermaid_not_removed: |command| {
        format!("Não foi possível remover o mermaid-cli. Para fazer à mão, rode:\n  {command}")
    },
    delete_state_prompt: |channel_dir, app_dir| {
        format!(
            "Apagar também o token do bot e o pareamento em {channel_dir} e as configurações em {app_dir}?"
        )
    },
    state_deleted: |channel_dir, app_dir| format!("{channel_dir} e {app_dir} apagados."),
    state_kept: |channel_dir, app_dir| {
        format!("Token do bot e pareamento mantidos em {channel_dir}, configurações em {app_dir}.")
    },
    uninstall_done: "Pronto. Abra um terminal novo, para ele carregar o shell sem o bcct.",
    no_saved_token: |command| format!("Nenhum token salvo. Rode antes:\n  {command}"),
    use_saved_bot: |username| format!("Usar o bot salvo, @{username}?"),
    token_prompt: "Token do bot (do @BotFather; não aparece no terminal): ",
    token_saved: |username, file| format!("Token do bot @{username} salvo em {file}."),
    no_pairing_message: concat!(
        "Nenhuma mensagem com o código chegou em ",
        crate::pairing_timeout_minutes!(),
        " min. Rode o setup de novo."
    ),
    already_paired: |accounts| format!("Bot já pareado com {accounts}."),
    pairing_choice_question: |accounts| {
        format!("O bot já está pareado com {accounts}. O que fazer?")
    },
    pairing_choices: PairingChoices {
        keep: "Manter esta conta",
        replace: "Trocar por outra conta (com um código novo)",
    },
    too_many_accounts: |count, command| {
        format!(
            "O access.json deixa {count} contas do Telegram falarem com o bot, mas ele só fala com uma. Rode '{command}' para deixar só a sua."
        )
    },
    permissions_skipped: |option| {
        format!(
            "O '{TELEGRAM_COMMAND}' não abre com {option}:\n  • com o canal ligado, uma mensagem no Telegram poderia fazer o Claude executar qualquer coisa sem te perguntar\nAbra sem essa opção."
        )
    },
    groups_warning: |username| {
        format!(
            "O @{username} pode entrar em grupos. No @BotFather mande /setjoingroups, escolha o @{username} e depois Disable."
        )
    },
    close_instance_before_pairing: concat!(
        "Feche a instância do '",
        crate::telegram_command!(),
        "' antes de parear, porque ela segura o bot."
    ),
    webhook_configured: |username| {
        format!("O bot @{username} tem webhook configurado; use um bot só para o Claude.")
    },
    send_pairing_code: |username, code, link| {
        let minutes = crate::pairing_timeout_minutes!();

        format!(
            "Para parear, abra este link e toque em Iniciar:\n  • {link}\nOu mande este código para @{username}:\n  • {code}\nAguardando até {minutes} min. Só a mensagem com esse código pareia."
        )
    },
    confirm_pairing: |label, user_id| format!("Parear com {label} (id {user_id})?"),
    pairing_cancelled: "Pareamento cancelado.",
    no_pairing_code: "Não consegui gerar o código de pareamento.",
    paired_chat_message: concat!(
        "Pareado com o Claude Code.\n\nRode '",
        crate::telegram_command!(),
        "' para conversar por aqui."
    ),
    paired_with: |label| format!("Pareado com {label}; só essa conta fala com o bot."),
    delay_question: "Minutos sem resposta no terminal antes de levar ao Telegram",
    delay_label: format_delay,
    delay_custom_prompt: "Minutos (0 = na hora): ",
    delay_custom_hint: "um número de minutos, 0 ou mais",
    delay_right_away_label: "Na hora",
    delay_per_kind: "Por tipo…",
    delay_per_kind_answer: "tipo",
    delay_kinds_info: "perguntas, permissões e aviso de espera",
    delay_kind_labels: ["Perguntas", "Pedidos de permissão", "Aviso de espera"],
    delay_kind_prompt: |kind| format!("{kind}, em minutos (0 = na hora): "),
    delay_kind_hint: "um número de minutos, 0 ou mais",
    delay_right_away: "na hora",
    delays_saved: |summary, file| format!("Atraso por tipo salvo em {file}:\n  • {summary}"),
    delays_kept: |summary| format!("Atraso por tipo mantido:\n  • {summary}"),
    delays_cleared: "Atraso por tipo desligado: o atraso único vale para tudo.",
    delays_already_off: "Atraso por tipo mantido: desligado, o atraso único vale para tudo.",
    delay_saved: |minutes, file| format!("Espera de {} salva em {file}.", format_delay(minutes)),
    reminder_question: "Minutos que uma pergunta de múltipla escolha espera no Telegram antes do lembrete para concluir",
    reminder_saved: |minutes, file| {
        format!("Lembrete após {} salvo em {file}.", format_delay(minutes))
    },
    quiet_question: "Horário de silêncio, sem mensagens no Telegram",
    quiet_off_label: "Desligado",
    quiet_presets: QuietPresets {
        outside_work: "Fora do horário comercial",
        full_night: "Noite completa",
        night: "Noite",
        late_night: "Madrugada",
    },
    quiet_start_prompt: "Início do silêncio (HH:MM): ",
    quiet_end_prompt: "Fim do silêncio (HH:MM): ",
    time_hint: "HH:MM, de 00:00 a 23:59",
    quiet_end_hint: |start| format!("HH:MM, de 00:00 a 23:59 e diferente de {start}"),
    quiet_saved: |value, file| format!("Silêncio {value} salvo em {file}."),
    quiet_off: "desligado",
    transcription_purpose: "Transforma em texto, aqui na sua máquina, os áudios que você manda pelo Telegram, para o Claude ler o que você falou.",
    transcription_question: "Transcrição local dos áudios",
    transcription_off_label: "Desligada",
    transcription_models: TranscriptionModels {
        base: "a mais rápida, usa menos RAM, boa para fala clara, ~150 MB de armazenamento",
        small: "mais precisa, mais lenta, usa mais RAM, ~490 MB de armazenamento",
        medium: "a mais precisa, bem mais lenta, usa muito mais RAM, ~1,5 GB de armazenamento",
    },
    transcription_disabled: "Transcrição desligada:\n  • o áudio chega ao Claude como anexo",
    python_env_failed: PythonEnvFailed {
        posix: concat!(
            "Não foi possível criar o ambiente Python. Instale um destes e rode o setup de novo:\n  • o uv (",
            crate::uv_posix_install_command!(),
            ")\n  • o venv do Python (no Debian e no Ubuntu, ",
            crate::python_venv_apt_command!(),
            ")"
        ),
        windows: concat!(
            "Não foi possível criar o ambiente Python. Instale um destes e rode o setup de novo:\n  • o uv (",
            crate::uv_windows_install_command!(),
            ")\n  • o Python do python.org, que traz o launcher py (",
            crate::python_windows_download_url!(),
            ")"
        ),
    },
    git_missing_setup: "O git não está instalado, e o Claude Code precisa dele para baixar os plugins. Instale e rode o setup de novo:\n  • Debian e Ubuntu: sudo apt install git\n  • Fedora: sudo dnf install git\n  • macOS: xcode-select --install",
    install_whisper: "instalar o faster-whisper",
    downloading_model: |model| {
        format!("Baixando o modelo {model} da transcrição (só na primeira vez)…")
    },
    model_download: "baixar o modelo",
    saved_bot_checking: "Conferindo o bot salvo…",
    token_checking: "Conferindo o token com o Telegram…",
    paired_account_checking: "Buscando a conta pareada…",
    pairing_preparing: "Preparando o pareamento…",
    pairing_waiting: "Aguardando a mensagem com o código no Telegram…",
    pairing_finishing: "Concluindo o pareamento…",
    whisper_env_creating: "Criando o ambiente Python da transcrição…",
    whisper_installing: "Instalando o faster-whisper…",
    model_removing: |model| format!("Removendo o modelo {model}…"),
    marketplace_removing: |name| format!("Removendo o marketplace '{name}'…"),
    transcription_removing: "Apagando os arquivos da transcrição…",
    mermaid_removing: "Removendo o mermaid-cli…",
    transcription_ready: |model| format!("Instalado:\n  • modelo {model} da transcrição local"),
    language_question: "Language / Idioma",
    language_saved: |locale, file| format!("Idioma {locale} salvo em {file}."),
    statusline_prompt: |example| {
        format!(
            "O rodapé do Claude Code (statusline) pode mostrar se o Telegram está conectado, assim:\n  • {example}\nMostrar?"
        )
    },
    statusline_installed: |file| format!("Statusline configurada em {file}."),
    statusline_kept: "Statusline mantida:\n  • a sua continua, sem o indicador do Telegram",
    statusline_skipped: "Statusline sem mudança.",
    statusline_choice_question: |preview, example| {
        format!(
            "Você já tem uma statusline ({preview}).\nOnde mostrar o indicador do Telegram ({example})?"
        )
    },
    statusline_choices: StatuslineChoices {
        after: "Junto da sua",
        replace: "No lugar da sua",
        custom: "Pedir ao Claude para customizar com a minha",
        keep: "Em lugar nenhum (manter só a sua)",
        keep_custom: "Manter a sua (já com o indicador)",
    },
    statusline_choice_hints: StatuslineChoiceHints {
        after: "a sua continua e o indicador aparece ao lado",
        replace: "só o indicador; a sua fica guardada e volta no uninstall",
        custom: concat!(
            "no próximo '",
            crate::telegram_command!(),
            "', o Claude junta o indicador à sua do jeito que você quiser"
        ),
        keep: "nada muda",
    },
    statusline_custom_kept: "Statusline mantida:\n  • a sua, com o indicador que o Claude juntou",
    statusline_custom_requested: concat!(
        "Pedido anotado:\n  • no próximo '",
        crate::telegram_command!(),
        "', o Claude pergunta como juntar o indicador à sua statusline"
    ),
    statusline_custom_needs_own: "Não há uma statusline sua para juntar o indicador; use on para mostrar só ele.",
    statusline_custom_prompt: |settings_file, current, indicator, example| {
        format!(
            "O setup do better-claude-code-telegram pediu que você junte o indicador do Telegram à minha statusline.\n\nMinha statusline hoje (statusLine em {settings_file}):\n  {current}\n\nO indicador é este comando:\n  {indicator}\nEle imprime o estado do Telegram com cor ANSI (por exemplo {example}) ou nada, e não lê a entrada.\n\nFaça assim:\n  • antes de mudar algo, pergunte como eu quero juntar os dois (onde fica o indicador, separador, cor)\n  • mude só a minha statusline, para ela chamar também o indicador\n  • se o arquivo do indicador não existir mais, a statusline continua funcionando sem ele\n  • no fim, mostre o que mudou"
        )
    },
    statusline_custom_left: |command| {
        format!(
            "A sua statusline ainda chama o indicador do Telegram, que o Claude juntou a ela. Peça ao Claude para tirar esta chamada:\n  {command}"
        )
    },
    statusline_chained: |file| {
        format!("Indicador do Telegram acrescentado depois da sua statusline em {file}.")
    },
    statusline_replaced: |file, backup| {
        format!("Statusline trocada em {file}; as configurações anteriores estão em {backup}.")
    },
    statusline_already: "O indicador do Telegram já está na sua statusline.",
    statusline_ours_question: |example| {
        format!(
            "O indicador do Telegram ({example}) já está na sua statusline. O que fazer com ele?"
        )
    },
    statusline_ours_choices: StatuslineOursChoices {
        keep: "Manter",
        remove: "Remover",
    },
    statusline_ours_hints: StatuslineOursHints {
        keep: "nada muda",
        restore: "a sua statusline anterior volta",
        remove: "o rodapé fica sem statusline",
    },
    statusline_ours_kept: "Statusline mantida com o indicador do Telegram.",
    statusline_restored: |file| format!("Sua statusline anterior voltou em {file}."),
    settings_invalid: |file| {
        format!(
            "{file} não é um objeto JSON válido. Corrija e rode o setup de novo; nada foi alterado."
        )
    },
    secretary_tip: concat!(
        "💡 Dica: deixe uma sessão do Claude Code só para o Telegram (a secretária), ou entregue o Telegram ao seu orquestrador: ",
        crate::repository_url!(),
        "/blob/main/docs/secretary/secretary.pt-br.md"
    ),
    done_all: concat!(
        "Pronto. Abra um terminal novo e rode '",
        crate::telegram_command!(),
        "'."
    ),
    done_reopen: concat!(
        "Pronto. Reabra o '",
        crate::telegram_command!(),
        "' para valer."
    ),
    done_live: "Pronto. Já vale para as próximas mensagens, sem reabrir nada.",
    done_new_terminal: "Pronto. Abra um terminal novo para valer.",
    question_released: |instance, headers| format!("Pergunta de [{instance}] solta: {headers}"),
    nothing_pending: |session_prefix| match session_prefix {
        Some(prefix) if !prefix.is_empty() => {
            format!("Nenhuma pergunta pendente da sessão {prefix}.")
        }
        _ => "Nenhuma pergunta pendente.".to_owned(),
    },
    file_not_saved: |file| format!("Não foi possível gravar {file}."),
    file_not_removed: |file| format!("Não foi possível remover {file}."),
    statusline_not_shown: "Não foi possível mostrar a statusline.",
    health_not_shown: "Não foi possível mostrar o resultado.",
    output_not_shown: "Não foi possível escrever na saída.",
    self_install_done: |version, channel| format!("bcct {version} instalado ({channel})."),
    self_install_unstable: |channel| {
        format!(
            "Esta é uma versão de teste ({channel}): ela pode mudar ou quebrar antes da estável."
        )
    },
    self_install_hash_mismatch: "O arquivo não confere com o hash esperado; nada foi instalado.",
    self_install_not_bcct: "O arquivo não respondeu como bcct; nada foi instalado.",
    self_install_failed: "Não foi possível instalar o bcct: falha ao ler ou gravar o arquivo ou a pasta do app.",
    self_install_usage: "Uso: bcct self-install <arquivo> --sha256 <hash> [--from npm|release|manual]",
    version_installed: "Instaladas:",
    version_active: "ativa",
    version_channels: ChannelNames {
        stable: "estável",
        beta: "beta",
        alpha: "alpha",
    },
    version_remove_hint: concat!(
        "Para apagar uma guardada: ",
        crate::setup_command!(),
        " uninstall <versão>"
    ),
    version_uninstall_hint: concat!(
        "Para desinstalar tudo: ",
        crate::setup_command!(),
        " uninstall"
    ),
    version_unstable: |channel| {
        format!("Versão de teste ({channel}). Para a estável: '{UPDATE_COMMAND} stable'.")
    },
    uninstall_version_removed: |version| format!("Apaguei a {version}."),
    uninstall_version_active: |version| {
        format!("A {version} está em uso. Troque antes com '{UPDATE_COMMAND}'.")
    },
    uninstall_version_missing: |version| format!("A {version} não está instalada."),
    uninstall_version_invalid: |word| {
        format!("{word} não é uma versão. Digite-a completa, como 0.2.1.")
    },
    session_start_notice: |plugin, binary| {
        format!("bcct: o plugin está na {plugin} e o binário na {binary}. Rode '{UPDATE_COMMAND}'.")
    },
    path_question: "Adicionar o comando bcct ao PATH, para usar 'bcct setup', 'bcct health' e os outros direto no terminal, sem o npx?",
    path_added: |file| {
        format!("{file} passou a adicionar o bcct ao PATH. Vale nos terminais novos.")
    },
    path_already: |file| format!("{file} já adiciona o bcct ao PATH."),
    path_removed: |file| format!("{file} não adiciona mais o bcct ao PATH."),
    path_off: concat!(
        "bcct fora do PATH. Para usar direto depois, rode '",
        crate::setup_command!(),
        " path'."
    ),
    user_path_added: "O bcct agora está no PATH do usuário no Windows (PowerShell, cmd e Git Bash). Vale para os terminais novos.",
    user_path_already: "O bcct já está no PATH do usuário no Windows.",
    user_path_removed: "O bcct não está mais no PATH do usuário no Windows.",
    user_path_failed: |reason| {
        format!("Não deu para alterar o PATH do usuário no Windows ({reason}). Nada foi alterado.")
    },
    hook_write_failed: |file, reason| {
        format!(
            "bcct: não consegui gravar {file} ({reason}). As mensagens do Telegram podem não chegar. Rode /bcct:health."
        )
    },
    hook_failed_often: |event, count, reason| {
        format!("bcct: o hook {event} falhou {count} vezes em 24 h ({reason}). Rode /bcct:health.")
    },
    hook_reasons: HookReasons {
        no_permission: "sem permissão de escrita",
        disk_full: "disco cheio",
        read_only: "sistema de arquivos só de leitura",
        quota: "cota de disco excedida",
        busy: "arquivo ocupado ou mexido por outra instância",
        input: "entrada inesperada do Claude Code",
    },
    stop_failure: StopFailureTexts {
        title: |head, instance| match instance {
            Some(name) => format!("{head} · o Claude parou · [{name}]"),
            None => format!("{head} · o Claude parou"),
        },
        reason_label: "Motivo",
        back_label: "Volta",
        next_label: "Depois",
        usage_limit: FailureCopy {
            head: "🪫 **Cota esgotada**",
            reason: "o limite de uso do seu plano foi atingido",
            next: "não continua sozinho, retome no terminal",
        },
        throttle: FailureCopy {
            head: "🐢 **API lenta**",
            reason: "a API está limitando as requisições (não é o limite de uso do seu plano)",
            next: "tente de novo no terminal",
        },
        billing: FailureCopy {
            head: "💲 **Cobrança**",
            reason: "há um problema de cobrança na sua conta",
            next: "confira a cobrança do seu plano e retome no terminal",
        },
        account_on_hold: FailureCopy {
            head: "🚫 **Conta suspensa**",
            reason: "sua conta está suspensa",
            next: "confira a situação da conta e retome no terminal",
        },
        authentication: FailureCopy {
            head: "🔑 **Login**",
            reason: "a autenticação falhou",
            next: "entre de novo no terminal",
        },
        oauth_org_not_allowed: FailureCopy {
            head: "🏢 **Organização sem acesso**",
            reason: "sua organização não pode usar este login",
            next: "entre com outra conta no terminal",
        },
        cloud_credential: FailureCopy {
            head: "🔧 **Credenciais da nuvem**",
            reason: "não foi possível carregar as credenciais do provedor de nuvem",
            next: "confira as credenciais da nuvem e retome no terminal",
        },
        server_error: FailureCopy {
            head: "🌩️ **API instável**",
            reason: "a API continua falhando (erro de servidor)",
            next: "tente de novo no terminal",
        },
        invalid_request: FailureCopy {
            head: "⛔ **Requisição recusada**",
            reason: "a API recusou a requisição",
            next: "revise o pedido e tente de novo no terminal",
        },
        unknown: FailureCopy {
            head: "💥 **Erro inesperado**",
            reason: "erro inesperado da API",
            next: "tente de novo no terminal",
        },
        next_continues_by_itself: |hour, when| {
            format!("continua sozinho {} {when}", portuguese_at(hour))
        },
        back_today: |hour, when| format!("{} {when}", portuguese_at(hour)),
        clock: |hour, minute| format!("{hour:02}:{minute:02}"),
        date_clock: |month, day, hour, minute| {
            format!(
                "{day:02}/{month:02} {} {hour:02}:{minute:02}",
                portuguese_at(hour)
            )
        },
        weekday_clock: |weekday, hour, minute| {
            format!(
                "{} {} {hour:02}:{minute:02}",
                portuguese_weekday(weekday),
                portuguese_at(hour)
            )
        },
        failure_released: |instance, text| format!("Aviso de erro de [{instance}] solto: {text}"),
        waiting_released: |instance| format!("Aviso de espera de [{instance}] solto"),
    },
    update: UpdateTexts {
        looking: "Procurando versões no npm",
        switching: |from, to| format!("Trocando o canal: #{from} → #{to}"),
        plugins: |from, to| format!("Plugins: {from} → {to}"),
        binary: |from, to| format!("Binário: {from} → {to}"),
        reload: "Vale nas sessões novas do Claude Code; nas abertas, rode /reload-plugins.",
        newest_stable: |version| format!("Já está na {version}, a estável mais nova."),
        already: |version| format!("Já está na {version}."),
        check: |from, to| format!("Atualizaria de {from} para {to} (plugins e binário)."),
        unstable_intro: |channel, version| {
            format!("Você está numa versão de teste ({channel} {version}).")
        },
        newest_alpha: |version| format!("Alpha mais nova: {version}"),
        newest_beta: |version| format!("Beta mais nova: {version}"),
        newest_stable_option: |version| format!("Estável mais nova: {version}"),
        the_current: "(a atual)",
        which: |numbers, default| format!("Qual? ({numbers}; Enter: {default}):"),
        pick: |version, options| format!("Versão de teste {version}. Escolha com {options}."),
        pick_option: |channel, version| format!("'{UPDATE_COMMAND} {channel}' ({version})"),
        or: " ou ",
        and: " e ",
        cleanup_question: |count, versions| {
            format!(
                "Há {count} versões de teste guardadas ({versions}). Apagar as que não estão em uso? (s/N):"
            )
        },
        cleaned: |versions| format!("Apaguei {versions}."),
        npm_failed: |reason| {
            format!("Não consegui buscar as versões no npm ({reason}). Tente de novo.")
        },
        bad_list: "A lista de versões veio num formato inesperado. Tente de novo daqui a pouco.",
        no_version: |version, newest| {
            format!("A versão {version} não existe. Mais novas: {newest}.")
        },
        no_channel: |channel| format!("Ainda não há versão {channel}."),
        no_plugins: concat!(
            "Os plugins não estão instalados. Rode '",
            crate::setup_command!(),
            "'."
        ),
        no_git: concat!(
            "O git não está instalado, e o Claude Code precisa dele para atualizar os plugins. Instale o git e rode '",
            crate::update_command!(),
            "' de novo."
        ),
        plugin_failed: |line| format!("Plugins: {line}. Rode '{UPDATE_COMMAND}' de novo."),
        plugin_stayed: |have, want| {
            format!(
                "O plugin telegram-hooks ficou na {have}, não na {want}. Rode '{UPDATE_COMMAND}' de novo."
            )
        },
        only_newest_stable: |version, newest| {
            format!(
                "Só dá para instalar a estável mais nova ({newest}), não a {version}. Rode '{UPDATE_COMMAND} stable'."
            )
        },
        no_hash: |version, platform| {
            format!("O plugin {version} não traz o hash do binário para {platform}.")
        },
        download_failed: |version, reason| {
            format!(
                "Binário: não consegui baixar a {version} do GitHub ({reason}). Os plugins já estão na {version}. Rode '{UPDATE_COMMAND}' de novo."
            )
        },
        binary_failed: |version, reason| {
            format!(
                "Binário: não consegui instalar a {version} ({reason}). Os plugins já estão na {version}. Rode '{UPDATE_COMMAND}' de novo."
            )
        },
        hash_mismatch: "hash diferente",
        not_bcct: |version| format!("não respondeu como bcct {version}"),
        usage: concat!(
            "Uso: ",
            crate::update_command!(),
            " [stable|beta|alpha|<versão>] [--check]"
        ),
    },
    fix: FixTexts {
        can_fix: "Posso consertar:",
        only_recommend: "Só recomendo:",
        question: "Quais consertar? (1, 2, ... ou todos; Enter: nenhum):",
        nothing: "Nada para consertar sozinho.",
        fixed: |action| format!("Consertado: {action}"),
        could_not: |action, error| format!("Não consegui: {action} ({error})"),
        checking_again: "Conferindo de novo:",
        how_to_apply: "Para aplicar, rode 'bcct health --fix --yes' ou escolha com '--only shell,protection'.",
        invalid_answer: |count| {
            format!("Responda com números da lista (1 a {count}), 'todos' ou Enter.")
        },
        unknown: |ids, valid| format!("Consertos desconhecidos: {ids}. Os possíveis são: {valid}."),
        shell: |rc| format!("regravar o shell.sh e a linha do {rc}"),
        protection: |settings| {
            format!("adicionar a regra que impede o Claude de ler o token em {settings}")
        },
        app_dir: |folder| format!("dar permissão de escrita em {folder}"),
        update: concat!("rodar '", crate::update_command!(), "'"),
    },
};
