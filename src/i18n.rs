//! 多语言：界面文案、语言检测与配置持久化
//!
//! 支持 10 种语言（中 / 英 / 日 / 韩 / 西 / 葡 / 法 / 德 / 俄 / 意）。
//! 翻译表按 `Lang::ALL` 的顺序存放；缺失的条目回退到英文。

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
    Ja,
    Ko,
    Es,
    Pt,
    Fr,
    De,
    Ru,
    It,
}

impl Lang {
    pub const ALL: [Lang; 10] = [
        Lang::Zh,
        Lang::En,
        Lang::Ja,
        Lang::Ko,
        Lang::Es,
        Lang::Pt,
        Lang::Fr,
        Lang::De,
        Lang::Ru,
        Lang::It,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Zh => "zh",
            Lang::En => "en",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
            Lang::Es => "es",
            Lang::Pt => "pt",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::Ru => "ru",
            Lang::It => "it",
        }
    }

    /// 语言自己的名字，用于 `psqc lang` 列表
    pub fn native(self) -> &'static str {
        match self {
            Lang::Zh => "中文",
            Lang::En => "English",
            Lang::Ja => "日本語",
            Lang::Ko => "한국어",
            Lang::Es => "Español",
            Lang::Pt => "Português",
            Lang::Fr => "Français",
            Lang::De => "Deutsch",
            Lang::Ru => "Русский",
            Lang::It => "Italiano",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|l| *l == self).unwrap_or(1)
    }
}

pub fn parse(code: &str) -> Option<Lang> {
    let c = code.trim().to_ascii_lowercase().replace('_', "-");
    let short = c.split('-').next().unwrap_or(&c);
    Lang::ALL.into_iter().find(|l| l.code() == short)
}

/// 系统语言：Windows 读 LANGID，类 Unix 读 LANG / LC_ALL
pub fn detect() -> Lang {
    if let Ok(v) = std::env::var("PSQC_LANG") {
        if let Some(l) = parse(&v) {
            return l;
        }
    }

    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        let langid = unsafe { GetUserDefaultUILanguage() };
        let primary = langid & 0x03ff;
        match primary {
            0x04 => Lang::Zh,
            0x11 => Lang::Ja,
            0x12 => Lang::Ko,
            0x0a => Lang::Es,
            0x16 => Lang::Pt,
            0x0c => Lang::Fr,
            0x07 => Lang::De,
            0x19 => Lang::Ru,
            0x10 => Lang::It,
            _ => Lang::En,
        }
    }

    #[cfg(not(windows))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(v) = std::env::var(key) {
                if let Some(l) = parse(&v) {
                    return l;
                }
            }
        }
        Lang::En
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(1); // 默认 English，init() 会覆盖

pub fn current() -> Lang {
    Lang::ALL[usize::from(CURRENT.load(Ordering::Relaxed)) % Lang::ALL.len()]
}

pub fn set(lang: Lang) {
    CURRENT.store(lang.index() as u8, Ordering::Relaxed);
}

/// 优先级：`--lang` > 配置 > PSQC_LANG / 系统
pub fn init(config_value: Option<&str>, flag: Option<&str>) {
    let chosen = flag
        .and_then(parse)
        .or_else(|| config_value.and_then(parse))
        .unwrap_or_else(detect);
    set(chosen);
}

struct Entry {
    key: &'static str,
    /// 顺序与 Lang::ALL 一致；空串表示回退英文
    vals: [&'static str; 10],
}

macro_rules! e {
    ($key:literal, $zh:literal, $en:literal, $ja:literal, $ko:literal, $es:literal, $pt:literal, $fr:literal, $de:literal, $ru:literal, $it:literal) => {
        Entry {
            key: $key,
            vals: [$zh, $en, $ja, $ko, $es, $pt, $fr, $de, $ru, $it],
        }
    };
}

static TABLE: &[Entry] = &[
    e!(
        "tui.templates",
        "模板",
        "Templates",
        "テンプレート",
        "템플릿",
        "Plantillas",
        "Modelos",
        "Modèles",
        "Vorlagen",
        "Шаблоны",
        "Modelli"
    ),
    e!(
        "tui.favorites",
        "收藏",
        "Favorites",
        "お気に入り",
        "즐겨찾기",
        "Favoritos",
        "Favoritos",
        "Favoris",
        "Favoriten",
        "Избранное",
        "Preferiti"
    ),
    e!(
        "tui.recent",
        "最近",
        "Recent",
        "最近",
        "최근",
        "Recientes",
        "Recentes",
        "Récents",
        "Zuletzt",
        "Недавние",
        "Recenti"
    ),
    e!(
        "tui.search_hint",
        "直接输入关键词搜索：支持中文（后台 / 游戏 / 文档）与拼写容错",
        "Type to search — fuzzy matching and spelling tolerance",
        "キーワードを入力して検索（あいまい検索・誤字許容）",
        "키워드를 입력해 검색 (퍼지 검색·오타 허용)",
        "Escribe para buscar — coincidencia difusa y tolerancia a errores",
        "Digite para buscar — busca aproximada e tolerância a erros",
        "Tapez pour rechercher — recherche floue et tolérance aux fautes",
        "Zum Suchen tippen — unscharfe Suche und Tippfehler-Toleranz",
        "Введите запрос — нечёткий поиск и исправление опечаток",
        "Scrivi per cercare — ricerca fuzzy e tolleranza agli errori"
    ),
    e!(
        "tui.template_count",
        "{n} 个模板",
        "Templates: {n}",
        "テンプレート: {n}",
        "템플릿: {n}",
        "Plantillas: {n}",
        "Modelos: {n}",
        "Modèles : {n}",
        "Vorlagen: {n}",
        "Шаблоны: {n}",
        "Modelli: {n}"
    ),
    e!(
        "tui.lang_count",
        "{n} 种语言",
        "Languages: {n}",
        "言語: {n}",
        "언어: {n}개",
        "Idiomas: {n}",
        "Idiomas: {n}",
        "Langues : {n}",
        "Sprachen: {n}",
        "Языков: {n}",
        "Lingue: {n}"
    ),
    e!(
        "tui.update_available",
        "↑ v{v} 可用 · psqc update  ",
        "↑ v{v} available · psqc update  ",
        "↑ v{v} が利用可能 · psqc update  ",
        "↑ v{v} 사용 가능 · psqc update  ",
        "↑ v{v} disponible · psqc update  ",
        "↑ v{v} disponível · psqc update  ",
        "↑ v{v} disponible · psqc update  ",
        "↑ v{v} verfügbar · psqc update  ",
        "↑ v{v} доступна · psqc update  ",
        "↑ v{v} disponibile · psqc update  "
    ),
    e!(
        "tui.matches",
        "{n} 个匹配",
        "Matches: {n}",
        "一致: {n} 件",
        "일치: {n}개",
        "Coincidencias: {n}",
        "Correspondências: {n}",
        "Correspondances : {n}",
        "Treffer: {n}",
        "Совпадений: {n}",
        "Corrispondenze: {n}"
    ),
    e!(
        "tui.no_match",
        "没有匹配的模板",
        "No matching templates",
        "一致するテンプレートがありません",
        "일치하는 템플릿이 없습니다",
        "No hay plantillas coincidentes",
        "Nenhum modelo correspondente",
        "Aucun modèle correspondant",
        "Keine passenden Vorlagen",
        "Подходящих шаблонов нет",
        "Nessun modello corrispondente"
    ),
    e!(
        "tui.no_match_hint",
        "换个关键词，或按 Esc 清空搜索",
        "Try another keyword, or press Esc to clear",
        "別のキーワードを試すか、Esc で検索をクリア",
        "다른 키워드를 입력하거나 Esc로 검색을 지우세요",
        "Prueba otra palabra o pulsa Esc para limpiar",
        "Tente outra palavra ou pressione Esc para limpar",
        "Essayez un autre mot-clé ou Échap pour effacer",
        "Anderes Stichwort versuchen oder Esc zum Löschen",
        "Попробуйте другое слово или Esc, чтобы очистить",
        "Prova un'altra parola o premi Esc per cancellare"
    ),
    e!(
        "tui.mode",
        "模式",
        "Mode",
        "モード",
        "모드",
        "Modo",
        "Modo",
        "Mode",
        "Modus",
        "Режим",
        "Modalità"
    ),
    e!(
        "tui.select",
        "选择",
        "Select",
        "選択",
        "선택",
        "Elegir",
        "Selecionar",
        "Choisir",
        "Auswählen",
        "Выбор",
        "Seleziona"
    ),
    e!(
        "tui.create",
        "创建",
        "Create",
        "作成",
        "생성",
        "Crear",
        "Criar",
        "Créer",
        "Erstellen",
        "Создать",
        "Crea"
    ),
    e!(
        "tui.folder",
        "文件夹",
        "Folder",
        "フォルダ",
        "폴더",
        "Carpeta",
        "Pasta",
        "Dossier",
        "Ordner",
        "Папка",
        "Cartella"
    ),
    e!(
        "tui.fav",
        "收藏",
        "Fav",
        "お気に入り",
        "즐겨찾기",
        "Fav",
        "Fav",
        "Favori",
        "Fav",
        "Избранное",
        "Preferiti"
    ),
    e!(
        "tui.quit",
        "退出",
        "Quit",
        "終了",
        "종료",
        "Salir",
        "Sair",
        "Quitter",
        "Beenden",
        "Выход",
        "Esci"
    ),
    e!(
        "tui.clear",
        "清空搜索",
        "Clear search",
        "検索をクリア",
        "검색 지우기",
        "Limpiar búsqueda",
        "Limpar busca",
        "Effacer la recherche",
        "Suche löschen",
        "Очистить поиск",
        "Cancella ricerca"
    ),
    e!(
        "tui.language",
        "语言",
        "Language",
        "言語",
        "언어",
        "Idioma",
        "Idioma",
        "Langue",
        "Sprache",
        "Язык",
        "Lingua"
    ),
    e!(
        "tui.project_generator",
        "项目生成器",
        "Project Generator",
        "プロジェクト生成",
        "프로젝트 생성기",
        "Generador de proyectos",
        "Gerador de projetos",
        "Générateur de projets",
        "Projektgenerator",
        "Генератор проектов",
        "Generatore di progetti"
    ),
    e!(
        "tui.too_small",
        "终端窗口太小（{w}×{h}），至少需要 58×13",
        "Terminal too small ({w}×{h}); need at least 58×13",
        "ターミナルが小さすぎます（{w}×{h}）。最低 58×13 必要です",
        "터미널이 너무 작습니다({w}×{h}). 최소 58×13 필요",
        "Terminal demasiado pequeño ({w}×{h}); mínimo 58×13",
        "Terminal pequeno demais ({w}×{h}); mínimo 58×13",
        "Terminal trop petit ({w}×{h}) ; minimum 58×13",
        "Terminal zu klein ({w}×{h}); mindestens 58×13",
        "Терминал слишком мал ({w}×{h}); нужно минимум 58×13",
        "Terminale troppo piccolo ({w}×{h}); minimo 58×13"
    ),
    e!(
        "tui.structure",
        "结构预览",
        "Structure",
        "構造プレビュー",
        "구조 미리보기",
        "Estructura",
        "Estrutura",
        "Structure",
        "Struktur",
        "Структура",
        "Struttura"
    ),
    e!(
        "tui.tags",
        "标签",
        "Tags",
        "タグ",
        "태그",
        "Etiquetas",
        "Tags",
        "Étiquettes",
        "Tags",
        "Теги",
        "Tag"
    ),
    e!(
        "tui.aliases",
        "别名",
        "Aliases",
        "別名",
        "별칭",
        "Alias",
        "Apelidos",
        "Alias",
        "Aliase",
        "Псевдонимы",
        "Alias"
    ),
    e!(
        "tui.default_name",
        "默认名",
        "Default name",
        "既定の名前",
        "기본 이름",
        "Nombre por defecto",
        "Nome padrão",
        "Nom par défaut",
        "Standardname",
        "Имя по умолчанию",
        "Nome predefinito"
    ),
    e!(
        "tui.requires",
        "依赖",
        "Requires",
        "依存",
        "의존성",
        "Requiere",
        "Requer",
        "Prérequis",
        "Abhängigkeiten",
        "Зависимости",
        "Requisiti"
    ),
    e!(
        "tui.files",
        "{n} 个文件",
        "Files: {n}",
        "ファイル: {n}",
        "파일: {n}개",
        "Archivos: {n}",
        "Arquivos: {n}",
        "Fichiers : {n}",
        "Dateien: {n}",
        "Файлов: {n}",
        "File: {n}"
    ),
    e!(
        "tui.more_lines",
        "… 还有 {n} 行 · 用 psqc info {id} 查看全部",
        "… {n} more lines · run psqc info {id} for all",
        "… 残り {n} 行 · psqc info {id} で全体表示",
        "… {n}줄 더 · psqc info {id}로 전체 보기",
        "… {n} líneas más · psqc info {id} para ver todo",
        "… mais {n} linhas · psqc info {id} para ver tudo",
        "… {n} lignes de plus · psqc info {id} pour tout voir",
        "… {n} weitere Zeilen · psqc info {id} für alles",
        "… ещё {n} строк · psqc info {id} для полного списка",
        "… altre {n} righe · psqc info {id} per tutto"
    ),
    e!(
        "tui.create_step",
        "创建工程 · 1/2",
        "Create project · 1/2",
        "プロジェクト作成 · 1/2",
        "프로젝트 생성 · 1/2",
        "Crear proyecto · 1/2",
        "Criar projeto · 1/2",
        "Créer le projet · 1/2",
        "Projekt erstellen · 1/2",
        "Создание проекта · 1/2",
        "Crea progetto · 1/2"
    ),
    e!(
        "tui.folder_step",
        "文件夹模板 · 1/2",
        "Folder template · 1/2",
        "フォルダテンプレート · 1/2",
        "폴더 템플릿 · 1/2",
        "Plantilla de carpeta · 1/2",
        "Modelo de pasta · 1/2",
        "Modèle dossier · 1/2",
        "Ordner-Vorlage · 1/2",
        "Шаблон папки · 1/2",
        "Modello cartella · 1/2"
    ),
    e!(
        "tui.name",
        "工程名",
        "Project name",
        "プロジェクト名",
        "프로젝트 이름",
        "Nombre del proyecto",
        "Nome do projeto",
        "Nom du projet",
        "Projektname",
        "Имя проекта",
        "Nome progetto"
    ),
    e!(
        "tui.use_default",
        "默认使用",
        "Default:",
        "既定:",
        "기본:",
        "Por defecto:",
        "Padrão:",
        "Par défaut :",
        "Standard:",
        "По умолчанию:",
        "Predefinito:"
    ),
    e!(
        "tui.enter_default",
        "（直接回车即可）",
        "(press Enter to accept)",
        "（Enter で確定）",
        "(Enter로 확정)",
        "(pulsa Enter)",
        "(pressione Enter)",
        "(Entrée pour valider)",
        "(Enter zum Bestätigen)",
        "(Enter — принять)",
        "(premi Invio)"
    ),
    e!(
        "tui.target_dir",
        "目标目录",
        "Target directory",
        "出力先",
        "대상 디렉터리",
        "Directorio destino",
        "Diretório de destino",
        "Répertoire cible",
        "Zielverzeichnis",
        "Каталог назначения",
        "Directory di destinazione"
    ),
    e!(
        "tui.git",
        "git 初始化",
        "git init",
        "git 初期化",
        "git 초기화",
        "git init",
        "git init",
        "git init",
        "git init",
        "git init",
        "git init"
    ),
    e!("tui.on", "开", "On", "オン", "켬", "Sí", "Sim", "Oui", "An", "Вкл", "Sì"),
    e!("tui.off", "关", "Off", "オフ", "끔", "No", "Não", "Non", "Aus", "Выкл", "No"),
    e!(
        "tui.create_btn",
        "创建",
        "Create",
        "作成",
        "생성",
        "Crear",
        "Criar",
        "Créer",
        "Erstellen",
        "Создать",
        "Crea"
    ),
    e!(
        "tui.toggle_git",
        "切换 git",
        "Toggle git",
        "git 切替",
        "git 전환",
        "Alternar git",
        "Alternar git",
        "Basculer git",
        "git umschalten",
        "Переключить git",
        "Attiva git"
    ),
    e!(
        "tui.back",
        "返回列表",
        "Back",
        "一覧へ戻る",
        "목록으로",
        "Volver",
        "Voltar",
        "Retour",
        "Zurück",
        "Назад",
        "Indietro"
    ),
    e!(
        "tui.quit_hint",
        "Ctrl+C 退出",
        "Ctrl+C quit",
        "Ctrl+C 終了",
        "Ctrl+C 종료",
        "Ctrl+C salir",
        "Ctrl+C sair",
        "Ctrl+C quitter",
        "Ctrl+C beenden",
        "Ctrl+C выход",
        "Ctrl+C esci"
    ),
    e!(
        "tui.folder_as_template",
        "文件夹即模板",
        "Folder as template",
        "フォルダをテンプレートに",
        "폴더를 템플릿으로",
        "Carpeta como plantilla",
        "Pasta como modelo",
        "Dossier comme modèle",
        "Ordner als Vorlage",
        "Папка как шаблон",
        "Cartella come modello"
    ),
    e!(
        "tui.folder_render_hint",
        "文本文件会渲染 {{变量}} 并做智能名称替换；二进制原样复制；自动遵守 .gitignore / .psqcignore / .psqc.toml",
        "Text files render {{variables}} and smart-name replacement; binaries copied as-is; honors .gitignore / .psqcignore / .psqc.toml",
        "テキストは {{変数}} を展開し名前を賢く置換、バイナリはそのままコピー。.gitignore / .psqcignore / .psqc.toml に従います",
        "텍스트는 {{변수}}를 렌더링하고 이름을 스마트 치환, 바이너리는 그대로 복사. .gitignore / .psqcignore / .psqc.toml 준수",
        "Los archivos de texto renderizan {{variables}} y sustituyen nombres; los binarios se copian tal cual; respeta .gitignore / .psqcignore / .psqc.toml",
        "Arquivos de texto renderizam {{variáveis}} e substituem nomes; binários são copiados; respeita .gitignore / .psqcignore / .psqc.toml",
        "Les fichiers texte rendent {{variables}} et remplacent les noms ; les binaires sont copiés tels quels ; respecte .gitignore / .psqcignore / .psqc.toml",
        "Textdateien rendern {{Variablen}} und ersetzen Namen; Binärdateien werden kopiert; beachtet .gitignore / .psqcignore / .psqc.toml",
        "Текстовые файлы подставляют {{переменные}} и заменяют имена; бинарные копируются как есть; учитываются .gitignore / .psqcignore / .psqc.toml",
        "I file di testo rendono {{variabili}} e sostituiscono i nomi; i binari vengono copiati; rispetta .gitignore / .psqcignore / .psqc.toml"
    ),
    e!(
        "tui.folder_scan_hint",
        "扫描时自动忽略 .git / node_modules / target / build 等，遵守 .gitignore 与 .psqcignore",
        "Skips .git / node_modules / target / build, honors .gitignore and .psqcignore",
        ".git / node_modules / target / build などを除外し、.gitignore と .psqcignore に従います",
        ".git / node_modules / target / build 등을 제외하고 .gitignore와 .psqcignore를 따릅니다",
        "Omite .git / node_modules / target / build y respeta .gitignore y .psqcignore",
        "Ignora .git / node_modules / target / build e respeita .gitignore e .psqcignore",
        "Ignore .git / node_modules / target / build et respecte .gitignore et .psqcignore",
        "Überspringt .git / node_modules / target / build und beachtet .gitignore und .psqcignore",
        "Пропускает .git / node_modules / target / build, учитывает .gitignore и .psqcignore",
        "Salta .git / node_modules / target / build e rispetta .gitignore e .psqcignore"
    ),
    e!(
        "tui.folder_smart_hint",
        "文本文件里的文件夹名会被智能替换为占位符（如 my-shop → {{slug}}），二进制文件原样复制",
        "Folder names in text files become placeholders (my-shop → {{slug}}); binaries copied as-is",
        "テキスト内のフォルダ名はプレースホルダーに置換（my-shop → {{slug}}）、バイナリはそのまま",
        "텍스트의 폴더 이름은 자리표시자로 치환(my-shop → {{slug}}), 바이너리는 그대로",
        "Los nombres de carpeta en textos pasan a marcadores (my-shop → {{slug}}); binarios tal cual",
        "Nomes de pasta em textos viram marcadores (my-shop → {{slug}}); binários como estão",
        "Les noms de dossier dans les textes deviennent des jetons (my-shop → {{slug}}) ; binaires tels quels",
        "Ordnernamen in Texten werden zu Platzhaltern (my-shop → {{slug}}); Binärdateien unverändert",
        "Имена папок в текстах заменяются плейсхолдерами (my-shop → {{slug}}); бинарные без изменений",
        "I nomi cartella nei testi diventano segnaposto (my-shop → {{slug}}); binari invariati"
    ),
    e!(
        "tui.folder_meta_hint",
        "可选的 .psqc.toml 能设置 id / name / language / aliases / tags / exclude / smart = false",
        "Optional .psqc.toml sets id / name / language / aliases / tags / exclude / smart = false",
        "任意の .psqc.toml で id / name / language / aliases / tags / exclude / smart = false を設定できます",
        "선택적 .psqc.toml로 id / name / language / aliases / tags / exclude / smart = false 설정 가능",
        "Un .psqc.toml opcional define id / name / language / aliases / tags / exclude / smart = false",
        "Um .psqc.toml opcional define id / name / language / aliases / tags / exclude / smart = false",
        "Un .psqc.toml facultatif définit id / name / language / aliases / tags / exclude / smart = false",
        "Eine optionale .psqc.toml setzt id / name / language / aliases / tags / exclude / smart = false",
        "Необязательный .psqc.toml задаёт id / name / language / aliases / tags / exclude / smart = false",
        "Un .psqc.toml opzionale imposta id / name / language / aliases / tags / exclude / smart = false"
    ),
    e!(
        "tui.folder_example",
        "例如 ./my-template、../shared-starter 或 D:\\templates\\web",
        "e.g. ./my-template, ../shared-starter or D:\\templates\\web",
        "例：./my-template、../shared-starter、D:\\templates\\web",
        "예: ./my-template, ../shared-starter, D:\\templates\\web",
        "p. ej. ./my-template, ../shared-starter o D:\\templates\\web",
        "ex.: ./my-template, ../shared-starter ou D:\\templates\\web",
        "ex. : ./my-template, ../shared-starter ou D:\\templates\\web",
        "z. B. ./my-template, ../shared-starter oder D:\\templates\\web",
        "напр. ./my-template, ../shared-starter или D:\\templates\\web",
        "es. ./my-template, ../shared-starter o D:\\templates\\web"
    ),
    e!(
        "tui.import",
        "导入",
        "Import",
        "インポート",
        "가져오기",
        "Importar",
        "Importar",
        "Importer",
        "Importieren",
        "Импорт",
        "Importa"
    ),
    e!(
        "tui.import_title",
        "把当前目录加入快速创建模板",
        "Add the current folder as a quick template",
        "現在のフォルダをクイックテンプレートに追加",
        "현재 폴더를 빠른 템플릿으로 추가",
        "Añadir la carpeta actual como plantilla rápida",
        "Adicionar a pasta atual como modelo rápido",
        "Ajouter le dossier actuel comme modèle rapide",
        "Aktuellen Ordner als Schnellvorlage hinzufügen",
        "Добавить текущую папку как быстрый шаблон",
        "Aggiungi la cartella corrente come modello rapido"
    ),
    e!(
        "tui.import_hint",
        "编辑模板名后按 Enter 保存；模板 id 自动生成，重名会自动加后缀",
        "Edit the name and press Enter to save; the id is auto-generated and suffixed if taken",
        "名前を編集して Enter で保存。id は自動生成され、重複時は接尾辞が付きます",
        "이름을 수정하고 Enter로 저장하세요. id는 자동 생성되며 중복 시 접미사가 붙습니다",
        "Edita el nombre y pulsa Enter para guardar; el id se genera solo y lleva sufijo si existe",
        "Edite o nome e pressione Enter para salvar; o id é gerado automaticamente e recebe sufixo se existir",
        "Modifiez le nom puis Entrée pour enregistrer ; l'id est généré et suffixé en cas de doublon",
        "Namen bearbeiten und Enter zum Speichern; die id wird erzeugt und bei Kollision ergänzt",
        "Измените имя и нажмите Enter; id создаётся автоматически, при совпадении добавляется суффикс",
        "Modifica il nome e premi Enter per salvare; l'id è generato e riceve un suffisso se esiste"
    ),
    e!(
        "tui.import_source",
        "来源目录",
        "Source folder",
        "元フォルダ",
        "원본 폴더",
        "Carpeta origen",
        "Pasta de origem",
        "Dossier source",
        "Quellordner",
        "Исходная папка",
        "Cartella sorgente"
    ),
    e!(
        "tui.import_name",
        "模板名",
        "Template name",
        "テンプレート名",
        "템플릿 이름",
        "Nombre de plantilla",
        "Nome do modelo",
        "Nom du modèle",
        "Vorlagenname",
        "Имя шаблона",
        "Nome modello"
    ),
    e!(
        "tui.import_binary",
        "包含二进制",
        "Include binaries",
        "バイナリを含む",
        "바이너리 포함",
        "Incluir binarios",
        "Incluir binários",
        "Inclure les binaires",
        "Binärdateien einschließen",
        "Включать бинарные файлы",
        "Includi binari"
    ),
    e!(
        "tui.import_save",
        "保存模板",
        "Save template",
        "テンプレートを保存",
        "템플릿 저장",
        "Guardar plantilla",
        "Salvar modelo",
        "Enregistrer le modèle",
        "Vorlage speichern",
        "Сохранить шаблон",
        "Salva modello"
    ),
    e!(
        "tui.import_ok",
        "已导入「{name}」 → {id}（{n} 个文件）",
        "Imported “{name}” → {id} ({n} files)",
        "「{name}」をインポート → {id}（{n} ファイル）",
        "\"{name}\" 가져옴 → {id} ({n}개 파일)",
        "Importado «{name}» → {id} ({n} archivos)",
        "Importado “{name}” → {id} ({n} arquivos)",
        "« {name} » importé → {id} ({n} fichiers)",
        "„{name}“ importiert → {id} ({n} Dateien)",
        "Импортировано «{name}» → {id} ({n} файлов)",
        "Importato «{name}» → {id} ({n} file)"
    ),
    e!(
        "tui.import_failed",
        "导入失败：{e}",
        "Import failed: {e}",
        "インポート失敗：{e}",
        "가져오기 실패: {e}",
        "Error al importar: {e}",
        "Falha ao importar: {e}",
        "Échec de l'import : {e}",
        "Import fehlgeschlagen: {e}",
        "Ошибка импорта: {e}",
        "Importazione fallita: {e}"
    ),
    e!(
        "tui.import_empty",
        "模板名不能为空",
        "Template name cannot be empty",
        "テンプレート名を入力してください",
        "템플릿 이름을 입력하세요",
        "El nombre no puede estar vacío",
        "O nome não pode ficar vazio",
        "Le nom ne peut pas être vide",
        "Der Name darf nicht leer sein",
        "Имя шаблона не может быть пустым",
        "Il nome non può essere vuoto"
    ),
    e!(
        "tui.next_step",
        "下一步",
        "Next",
        "次へ",
        "다음",
        "Siguiente",
        "Próximo",
        "Suivant",
        "Weiter",
        "Далее",
        "Avanti"
    ),
    e!(
        "tui.preview_failed",
        "（无法预览：{e}）",
        "(preview failed: {e})",
        "（プレビュー不可：{e}）",
        "(미리보기 실패: {e})",
        "(no se pudo previsualizar: {e})",
        "(falha na prévia: {e})",
        "(aperçu impossible : {e})",
        "(Vorschau fehlgeschlagen: {e})",
        "(не удалось показать: {e})",
        "(anteprima non disponibile: {e})"
    ),
    e!(
        "tui.folder_title",
        "把任意文件夹当作模板",
        "Use any folder as a template",
        "任意のフォルダをテンプレートに",
        "모든 폴더를 템플릿으로",
        "Usa cualquier carpeta como plantilla",
        "Use qualquer pasta como modelo",
        "Utiliser un dossier comme modèle",
        "Beliebigen Ordner als Vorlage nutzen",
        "Любая папка как шаблон",
        "Usa qualsiasi cartella come modello"
    ),
    e!(
        "tui.enter_folder",
        "请输入文件夹路径",
        "Enter a folder path",
        "フォルダパスを入力",
        "폴더 경로를 입력하세요",
        "Introduce una ruta de carpeta",
        "Digite um caminho de pasta",
        "Saisissez un chemin de dossier",
        "Ordnerpfad eingeben",
        "Введите путь к папке",
        "Inserisci un percorso"
    ),
    e!(
        "tui.folder_missing",
        "文件夹不存在：{p}",
        "Folder not found: {p}",
        "フォルダがありません：{p}",
        "폴더가 없습니다: {p}",
        "La carpeta no existe: {p}",
        "Pasta não encontrada: {p}",
        "Dossier introuvable : {p}",
        "Ordner nicht gefunden: {p}",
        "Папка не найдена: {p}",
        "Cartella non trovata: {p}"
    ),
    e!(
        "tui.name_empty",
        "工程名不能为空",
        "Project name cannot be empty",
        "プロジェクト名は必須です",
        "프로젝트 이름은 비울 수 없습니다",
        "El nombre no puede estar vacío",
        "O nome não pode ficar vazio",
        "Le nom ne peut pas être vide",
        "Der Name darf nicht leer sein",
        "Имя не может быть пустым",
        "Il nome non può essere vuoto"
    ),
    e!(
        "tui.name_invalid",
        "工程名不能包含 / \\ :",
        "Project name cannot contain / \\ :",
        "プロジェクト名に / \\ : は使えません",
        "프로젝트 이름에 / \\ :를 쓸 수 없습니다",
        "El nombre no puede contener / \\ :",
        "O nome não pode conter / \\ :",
        "Le nom ne peut contenir / \\ :",
        "Der Name darf / \\ : nicht enthalten",
        "Имя не может содержать / \\ :",
        "Il nome non può contenere / \\ :"
    ),
    e!(
        "tui.fav_added",
        "已收藏 {id}（Ctrl+S 取消）",
        "Added {id} to favorites (Ctrl+S to remove)",
        "{id} をお気に入りに追加（Ctrl+S で解除）",
        "{id} 즐겨찾기에 추가 (Ctrl+S로 해제)",
        "{id} añadido a favoritos (Ctrl+S para quitar)",
        "{id} adicionado aos favoritos (Ctrl+S para remover)",
        "{id} ajouté aux favoris (Ctrl+S pour retirer)",
        "{id} zu Favoriten hinzugefügt (Ctrl+S entfernt)",
        "{id} добавлен в избранное (Ctrl+S — убрать)",
        "{id} aggiunto ai preferiti (Ctrl+S per rimuovere)"
    ),
    e!(
        "tui.fav_removed",
        "已取消收藏 {id}",
        "Removed {id} from favorites",
        "{id} をお気に入りから削除",
        "{id} 즐겨찾기에서 제거",
        "{id} eliminado de favoritos",
        "{id} removido dos favoritos",
        "{id} retiré des favoris",
        "{id} aus Favoriten entfernt",
        "{id} удалён из избранного",
        "{id} rimosso dai preferiti"
    ),
    e!(
        "tui.view_status",
        "{icon} {label} · {n} 个",
        "{icon} {label} · {n}",
        "{icon} {label} · {n} 件",
        "{icon} {label} · {n}개",
        "{icon} {label} · {n}",
        "{icon} {label} · {n}",
        "{icon} {label} · {n}",
        "{icon} {label} · {n}",
        "{icon} {label} · {n}",
        "{icon} {label} · {n}"
    ),
    e!(
        "tui.lang_switched",
        "语言已切换为 {lang}",
        "Language switched to {lang}",
        "言語を {lang} に切り替えました",
        "언어를 {lang}(으)로 전환했습니다",
        "Idioma cambiado a {lang}",
        "Idioma alterado para {lang}",
        "Langue passée en {lang}",
        "Sprache auf {lang} umgestellt",
        "Язык переключён на {lang}",
        "Lingua cambiata in {lang}"
    ),
    e!(
        "list.empty",
        "没有匹配的模板",
        "No matching templates",
        "一致するテンプレートがありません",
        "일치하는 템플릿이 없습니다",
        "No hay plantillas coincidentes",
        "Nenhum modelo correspondente",
        "Aucun modèle correspondant",
        "Keine passenden Vorlagen",
        "Подходящих шаблонов нет",
        "Nessun modello corrispondente"
    ),
    e!(
        "list.hint",
        "试试 psqc search <关键词> 或 psqc ui 交互浏览",
        "Try psqc search <keyword> or psqc ui",
        "psqc search <キーワード> か psqc ui を試してください",
        "psqc search <키워드> 또는 psqc ui를 사용해 보세요",
        "Prueba psqc search <palabra> o psqc ui",
        "Tente psqc search <palavra> ou psqc ui",
        "Essayez psqc search <mot> ou psqc ui",
        "Versuchen Sie psqc search <wort> oder psqc ui",
        "Попробуйте psqc search <слово> или psqc ui",
        "Prova psqc search <parola> o psqc ui"
    ),
    e!(
        "list.col_language",
        "语言",
        "Language",
        "言語",
        "언어",
        "Idioma",
        "Idioma",
        "Langue",
        "Sprache",
        "Язык",
        "Lingua"
    ),
    e!(
        "list.col_template",
        "模板",
        "Template",
        "テンプレート",
        "템플릿",
        "Plantilla",
        "Modelo",
        "Modèle",
        "Vorlage",
        "Шаблон",
        "Modello"
    ),
    e!(
        "list.col_alias",
        "别名",
        "Aliases",
        "別名",
        "별칭",
        "Alias",
        "Apelidos",
        "Alias",
        "Aliase",
        "Псевдонимы",
        "Alias"
    ),
    e!(
        "list.footer",
        "共 {n} 个模板（内置 {b} · 自定义 {u}）· psqc <模板> <工程名> 创建 · psqc ui 交互选择 · psqc info <模板> 查看结构",
        "Templates: {n} (built-in {b} · custom {u}) · psqc <template> <name> to create · psqc ui to browse · psqc info <template> for details",
        "テンプレート: {n} 件（組み込み {b} · カスタム {u}）· psqc <テンプレート> <名前> で作成 · psqc ui で選択 · psqc info <テンプレート> で詳細",
        "템플릿: {n}개 (내장 {b} · 사용자 {u}) · psqc <템플릿> <이름>으로 생성 · psqc ui로 선택 · psqc info <템플릿>으로 상세 보기",
        "Plantillas: {n} (integradas {b} · propias {u}) · psqc <plantilla> <nombre> para crear · psqc ui para elegir · psqc info <plantilla> para detalles",
        "Modelos: {n} (internos {b} · próprios {u}) · psqc <modelo> <nome> para criar · psqc ui para escolher · psqc info <modelo> para detalhes",
        "Modèles : {n} (intégrés {b} · personnalisés {u}) · psqc <modèle> <nom> pour créer · psqc ui pour choisir · psqc info <modèle> pour le détail",
        "Vorlagen: {n} (integriert {b} · eigen {u}) · psqc <Vorlage> <Name> zum Erstellen · psqc ui zum Auswählen · psqc info <Vorlage> für Details",
        "Шаблоны: {n} (встроенных {b} · своих {u}) · psqc <шаблон> <имя> для создания · psqc ui для выбора · psqc info <шаблон> для деталей",
        "Modelli: {n} (integrati {b} · personalizzati {u}) · psqc <modello> <nome> per creare · psqc ui per scegliere · psqc info <modello> per i dettagli"
    ),
    e!(
        "search.title",
        "搜索「{q}」",
        "Search \"{q}\"",
        "「{q}」を検索",
        "\"{q}\" 검색",
        "Buscar \"{q}\"",
        "Buscar \"{q}\"",
        "Rechercher « {q} »",
        "Suche \"{q}\"",
        "Поиск «{q}»",
        "Cerca \"{q}\""
    ),
    e!(
        "search.results",
        "{n} 个结果",
        "Results: {n}",
        "結果: {n} 件",
        "결과: {n}개",
        "Resultados: {n}",
        "Resultados: {n}",
        "Résultats : {n}",
        "Ergebnisse: {n}",
        "Результатов: {n}",
        "Risultati: {n}"
    ),
    e!(
        "search.match",
        "匹配",
        "Match",
        "一致",
        "일치",
        "Coincidencia",
        "Correspondência",
        "Correspondance",
        "Treffer",
        "Совпадение",
        "Corrispondenza"
    ),
    e!(
        "search.refine",
        "共 {n} 个模板，请写更具体的关键词",
        "{n} templates total; try a more specific keyword",
        "全 {n} 件です。より具体的なキーワードを入力してください",
        "총 {n}개입니다. 더 구체적인 키워드를 입력하세요",
        "Hay {n} plantillas; prueba una palabra más concreta",
        "Há {n} modelos; tente uma palavra mais específica",
        "{n} modèles au total ; essayez un mot plus précis",
        "{n} Vorlagen insgesamt; versuchen Sie ein genaueres Stichwort",
        "Всего {n} шаблонов; уточните запрос",
        "{n} modelli in totale; prova una parola più specifica"
    ),
    e!(
        "search.none",
        "没有找到与「{q}」相关的模板",
        "No templates found for \"{q}\"",
        "「{q}」に一致するテンプレートはありません",
        "\"{q}\"에 맞는 템플릿이 없습니다",
        "No se encontraron plantillas para \"{q}\"",
        "Nenhum modelo encontrado para \"{q}\"",
        "Aucun modèle trouvé pour « {q} »",
        "Keine Vorlage gefunden für \"{q}\"",
        "Шаблоны по запросу «{q}» не найдены",
        "Nessun modello trovato per \"{q}\""
    ),
    e!(
        "search.suggest",
        "可以试试：前端 后端 桌面 小程序 游戏 文档 命令行 ai 数据 插件 部署 论文 跨平台",
        "Try: frontend backend desktop mini-program game docs cli ai data plugin deploy paper cross-platform",
        "例：フロントエンド バックエンド デスクトップ ミニプログラム ゲーム ドキュメント CLI AI データ プラグイン デプロイ 論文 クロスプラットフォーム",
        "예: 프론트엔드 백엔드 데스크톱 미니프로그램 게임 문서 CLI AI 데이터 플러그인 배포 논문 크로스플랫폼",
        "Prueba: frontend backend escritorio miniprograma juego docs cli ai datos plugin despliegue paper multiplataforma",
        "Tente: frontend backend desktop miniprograma jogo docs cli ai dados plugin deploy paper multiplataforma",
        "Essayez : frontend backend bureau mini-programme jeu docs cli ia données plugin déploiement article multiplateforme",
        "Versuchen Sie: Frontend Backend Desktop Miniprogramm Spiel Doku CLI KI Daten Plugin Deployment Paper plattformübergreifend",
        "Попробуйте: фронтенд бэкенд десктоп мини-программа игра документация CLI ИИ данные плагин деплой статья кроссплатформа",
        "Prova: frontend backend desktop mini-programma gioco docs cli ai dati plugin deploy paper multipiattaforma"
    ),
    e!(
        "info.source",
        "来源",
        "Source",
        "取得元",
        "출처",
        "Origen",
        "Origem",
        "Source",
        "Quelle",
        "Источник",
        "Origine"
    ),
    e!(
        "create.new_files",
        "新建 {n} 个文件",
        "New files: {n}",
        "{n} ファイル作成",
        "{n}개 파일 생성",
        "{n} archivos nuevos",
        "{n} arquivos novos",
        "{n} nouveaux fichiers",
        "{n} neue Dateien",
        "{n} новых файлов",
        "{n} nuovi file"
    ),
    e!(
        "create.updated",
        "覆盖 {n} 个",
        "Overwritten: {n}",
        "{n} 件上書き",
        "{n}개 덮어씀",
        "{n} sobrescritos",
        "{n} sobrescritos",
        "{n} écrasés",
        "{n} überschrieben",
        "{n} перезаписано",
        "{n} sovrascritti"
    ),
    e!(
        "create.unchanged",
        "{n} 个无变化",
        "Unchanged: {n}",
        "{n} 件変更なし",
        "{n}개 변경 없음",
        "{n} sin cambios",
        "{n} sem alterações",
        "{n} inchangés",
        "{n} unverändert",
        "{n} без изменений",
        "{n} invariati"
    ),
    e!(
        "create.dirs",
        "{n} 个目录",
        "Dirs: {n}",
        "{n} ディレクトリ",
        "{n}개 디렉터리",
        "{n} directorios",
        "{n} diretórios",
        "{n} dossiers",
        "{n} Ordner",
        "{n} папок",
        "{n} cartelle"
    ),
    e!(
        "create.gitkeep",
        "{n} 个 .gitkeep",
        "{n} .gitkeep files",
        "{n} 個の .gitkeep",
        "{n}개 .gitkeep",
        "{n} .gitkeep",
        "{n} .gitkeep",
        "{n} .gitkeep",
        "{n} .gitkeep",
        "{n} .gitkeep",
        "{n} .gitkeep"
    ),
    e!(
        "create.no_change",
        "无变更",
        "no changes",
        "変更なし",
        "변경 없음",
        "sin cambios",
        "sem alterações",
        "aucun changement",
        "keine Änderungen",
        "без изменений",
        "nessuna modifica"
    ),
    e!(
        "create.elapsed",
        "用时 {s}s · 写入 {ms} ms",
        "{s}s · write {ms} ms",
        "{s} 秒 · 書き込み {ms} ms",
        "{s}초 · 쓰기 {ms} ms",
        "{s}s · escritura {ms} ms",
        "{s}s · gravação {ms} ms",
        "{s} s · écriture {ms} ms",
        "{s}s · Schreiben {ms} ms",
        "{s} с · запись {ms} мс",
        "{s}s · scrittura {ms} ms"
    ),
    e!(
        "create.git_done",
        "已初始化 git 仓库",
        "Initialized git repository",
        "git リポジトリを初期化しました",
        "git 저장소를 초기화했습니다",
        "Repositorio git inicializado",
        "Repositório git inicializado",
        "Dépôt git initialisé",
        "Git-Repository initialisiert",
        "Репозиторий git инициализирован",
        "Repository git inizializzato"
    ),
    e!(
        "create.git_skip",
        "git 初始化跳过：{e}",
        "git init skipped: {e}",
        "git 初期化をスキップ：{e}",
        "git 초기화 건너뜀: {e}",
        "git init omitido: {e}",
        "git init ignorado: {e}",
        "git init ignoré : {e}",
        "git init übersprungen: {e}",
        "git init пропущен: {e}",
        "git init saltato: {e}"
    ),
    e!(
        "lang.hint",
        "psqc lang <code> 切换并写入配置 · --temp 只本次生效 · --config <FILE> 指定写入文件",
        "psqc lang <code> to switch and save · --temp for this run only · --config <FILE> to choose the file",
        "psqc lang <code> で切替・保存 · --temp は今回のみ · --config <FILE> で保存先指定",
        "psqc lang <code>로 전환·저장 · --temp는 이번만 · --config <FILE>로 파일 지정",
        "psqc lang <code> cambia y guarda · --temp solo esta vez · --config <FILE> elige el archivo",
        "psqc lang <code> altera e salva · --temp só nesta execução · --config <FILE> escolhe o arquivo",
        "psqc lang <code> change et enregistre · --temp pour cette fois · --config <FILE> choisit le fichier",
        "psqc lang <code> wechselt und speichert · --temp nur diesmal · --config <FILE> wählt die Datei",
        "psqc lang <code> переключает и сохраняет · --temp только сейчас · --config <FILE> задаёт файл",
        "psqc lang <code> cambia e salva · --temp solo stavolta · --config <FILE> sceglie il file"
    ),
    e!(
        "info.scale_label",
        "规模",
        "Scale",
        "規模",
        "규모",
        "Escala",
        "Escala",
        "Taille",
        "Umfang",
        "Масштаб",
        "Dimensione"
    ),
    e!(
        "info.scale",
        "{f} 个文件 / {d} 个空目录",
        "Files: {f} / empty dirs: {d}",
        "ファイル: {f} / 空ディレクトリ: {d}",
        "파일: {f}개 / 빈 디렉터리: {d}개",
        "Archivos: {f} / directorios vacíos: {d}",
        "Arquivos: {f} / diretórios vazios: {d}",
        "Fichiers : {f} / dossiers vides : {d}",
        "Dateien: {f} / leere Ordner: {d}",
        "Файлов: {f} / пустых папок: {d}",
        "File: {f} / cartelle vuote: {d}"
    ),
    e!(
        "info.deps",
        "依赖与获取方式",
        "Dependencies",
        "依存関係と入手方法",
        "의존성 및 설치",
        "Dependencias",
        "Dependências",
        "Dépendances",
        "Abhängigkeiten",
        "Зависимости",
        "Dipendenze"
    ),
    e!(
        "info.options",
        "可选项",
        "Options",
        "オプション",
        "옵션",
        "Opciones",
        "Opções",
        "Options",
        "Optionen",
        "Опции",
        "Opzioni"
    ),
    e!(
        "tui.options",
        "选择可选依赖",
        "Optional extras",
        "追加オプション",
        "추가 옵션",
        "Extras opcionales",
        "Extras opcionais",
        "Options supplémentaires",
        "Optionale Extras",
        "Дополнительно",
        "Extra opzionali"
    ),
    e!(
        "tui.options_hint",
        "空格勾选 · Enter 下一步 · Esc 返回",
        "Space toggle · Enter next · Esc back",
        "Space 切替 · Enter 次へ · Esc 戻る",
        "Space 선택 · Enter 다음 · Esc 뒤로",
        "Espacio alternar · Enter siguiente · Esc volver",
        "Espaço alternar · Enter próximo · Esc voltar",
        "Espace basculer · Enter suivant · Esc retour",
        "Leertaste wählen · Enter weiter · Esc zurück",
        "Пробел выбрать · Enter далее · Esc назад",
        "Spazio seleziona · Enter avanti · Esc indietro"
    ),
    e!(
        "tui.option_default",
        "默认",
        "default",
        "既定",
        "기본",
        "predeterminado",
        "padrão",
        "par défaut",
        "Standard",
        "по умолчанию",
        "predefinito"
    ),
    e!(
        "wizard.options",
        "可选扩展",
        "Optional extras",
        "追加オプション",
        "추가 옵션",
        "Extras opcionales",
        "Extras opcionais",
        "Options supplémentaires",
        "Optionale Extras",
        "Дополнительно",
        "Extra opzionali"
    ),
    e!(
        "wizard.options_prompt",
        "选择编号（空格分隔，all 全开 / none 全关，回车用默认）：",
        "Pick numbers (space separated; all / none; Enter for defaults):",
        "番号を選択（スペース区切り、all / none、Enter で既定）：",
        "번호 선택 (공백 구분, all / none, Enter 기본):",
        "Elige números (separados por espacio; all / none; Enter = predeterminado):",
        "Escolha números (separados por espaço; all / none; Enter = padrão):",
        "Choisissez des numéros (espacés ; all / none ; Entrée = défaut) :",
        "Nummern wählen (Leerzeichen; all / none; Enter = Standard):",
        "Выберите номера (через пробел; all / none; Enter — по умолчанию):",
        "Scegli i numeri (separati da spazio; all / none; Invio = predefiniti):"
    ),
    e!(
        "info.structure",
        "结构预览",
        "Structure",
        "構造プレビュー",
        "구조 미리보기",
        "Estructura",
        "Estrutura",
        "Structure",
        "Struktur",
        "Структура",
        "Struttura"
    ),
    e!(
        "info.notes",
        "生成后建议",
        "Next steps",
        "生成後の推奨手順",
        "생성 후 권장 단계",
        "Pasos siguientes",
        "Próximos passos",
        "Étapes suivantes",
        "Nächste Schritte",
        "Дальнейшие шаги",
        "Passi successivi"
    ),
    e!(
        "info.vars",
        "变量（示例值）",
        "Variables (sample)",
        "変数（例）",
        "변수 (예시)",
        "Variables (ejemplo)",
        "Variáveis (exemplo)",
        "Variables (exemple)",
        "Variablen (Beispiel)",
        "Переменные (пример)",
        "Variabili (esempio)"
    ),
    e!(
        "info.footer",
        "创建：psqc {id} <工程名>  ·  交互：psqc ui  ·  补齐到已有工程：psqc sync {id}",
        "Create: psqc {id} <name>  ·  Browse: psqc ui  ·  Sync into an existing project: psqc sync {id}",
        "作成：psqc {id} <名前>  ·  対話：psqc ui  ·  既存工程へ補完：psqc sync {id}",
        "생성: psqc {id} <이름>  ·  대화형: psqc ui  ·  기존 프로젝트에 보충: psqc sync {id}",
        "Crear: psqc {id} <nombre>  ·  Interactivo: psqc ui  ·  Sincronizar: psqc sync {id}",
        "Criar: psqc {id} <nome>  ·  Interativo: psqc ui  ·  Sincronizar: psqc sync {id}",
        "Créer : psqc {id} <nom>  ·  Interactif : psqc ui  ·  Synchroniser : psqc sync {id}",
        "Erstellen: psqc {id} <Name>  ·  Interaktiv: psqc ui  ·  Abgleichen: psqc sync {id}",
        "Создать: psqc {id} <имя>  ·  Интерактивно: psqc ui  ·  Дополнить: psqc sync {id}",
        "Crea: psqc {id} <nome>  ·  Interattivo: psqc ui  ·  Sincronizza: psqc sync {id}"
    ),
    e!(
        "create.dry_run",
        "预演模式：以下结构将被创建，未写入磁盘",
        "Dry run: the structure below would be created; nothing written",
        "ドライラン：以下の構造を作成予定（書き込みなし）",
        "드라이런: 아래 구조가 생성될 예정이며 디스크에는 쓰지 않습니다",
        "Simulación: se crearía la estructura siguiente, sin escribir",
        "Simulação: a estrutura abaixo seria criada, sem gravar",
        "Simulation : la structure ci-dessous serait créée, sans écriture",
        "Probelauf: die Struktur würde erstellt, nichts geschrieben",
        "Пробный запуск: структура будет создана, но не записана",
        "Prova: la struttura verrebbe creata, senza scrivere"
    ),
    e!(
        "create.next",
        "下一步",
        "Next steps",
        "次のステップ",
        "다음 단계",
        "Siguiente",
        "Próximos passos",
        "Étapes suivantes",
        "Nächste Schritte",
        "Дальнейшие шаги",
        "Passi successivi"
    ),
    e!(
        "create.execute",
        "执行后续步骤",
        "Running next steps",
        "次のステップを実行",
        "다음 단계 실행",
        "Ejecutando pasos",
        "Executando próximos passos",
        "Exécution des étapes",
        "Nächste Schritte ausführen",
        "Выполнение шагов",
        "Esecuzione passi"
    ),
    e!(
        "create.done",
        "完成",
        "done",
        "完了",
        "완료",
        "hecho",
        "concluído",
        "terminé",
        "fertig",
        "готово",
        "fatto"
    ),
    e!(
        "common.error",
        "错误：",
        "Error: ",
        "エラー：",
        "오류: ",
        "Error: ",
        "Erro: ",
        "Erreur : ",
        "Fehler: ",
        "Ошибка: ",
        "Errore: "
    ),
    e!(
        "common.tip",
        "提示：psqc help 查看用法 · psqc search <关键词> 搜索模板 · psqc ui 交互选择",
        "Tip: psqc help · psqc search <keyword> · psqc ui",
        "ヒント：psqc help で使い方 · psqc search <キーワード> · psqc ui",
        "팁: psqc help · psqc search <키워드> · psqc ui",
        "Ayuda: psqc help · psqc search <palabra> · psqc ui",
        "Dica: psqc help · psqc search <palavra> · psqc ui",
        "Aide : psqc help · psqc search <mot> · psqc ui",
        "Tipp: psqc help · psqc search <Stichwort> · psqc ui",
        "Подсказка: psqc help · psqc search <слово> · psqc ui",
        "Suggerimento: psqc help · psqc search <parola> · psqc ui"
    ),
    e!(
        "help.templates",
        "可用模板",
        "Available templates",
        "利用可能なテンプレート",
        "사용 가능한 템플릿",
        "Plantillas disponibles",
        "Modelos disponíveis",
        "Modèles disponibles",
        "Verfügbare Vorlagen",
        "Доступные шаблоны",
        "Modelli disponibili"
    ),
    e!(
        "help.examples",
        "示例：psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "Examples: psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "例：psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "예: psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "Ejemplos: psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "Exemplos: psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "Exemples : psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "Beispiele: psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "Примеры: psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop",
        "Esempi: psqc javaweb my-app · psqc vite-react shop --run · psqc ./my-folder shop · psqc ui · psqc search react · psqc info flask · psqc run vite-react -d shop"
    ),
    e!(
        "lang.current",
        "当前语言：{name}（{code}）",
        "Current language: {name} ({code})",
        "現在の言語：{name}（{code}）",
        "현재 언어: {name} ({code})",
        "Idioma actual: {name} ({code})",
        "Idioma atual: {name} ({code})",
        "Langue actuelle : {name} ({code})",
        "Aktuelle Sprache: {name} ({code})",
        "Текущий язык: {name} ({code})",
        "Lingua attuale: {name} ({code})"
    ),
    e!(
        "lang.available",
        "可用语言",
        "Available languages",
        "利用可能な言語",
        "사용 가능한 언어",
        "Idiomas disponibles",
        "Idiomas disponíveis",
        "Langues disponibles",
        "Verfügbare Sprachen",
        "Доступные языки",
        "Lingue disponibili"
    ),
    e!(
        "lang.set",
        "语言已切换为 {name}（{code}），配置文件：{path}",
        "Language set to {name} ({code}); config: {path}",
        "言語を {name}（{code}）に変更しました。設定：{path}",
        "언어를 {name}({code})(으)로 변경했습니다. 설정: {path}",
        "Idioma cambiado a {name} ({code}); configuración: {path}",
        "Idioma alterado para {name} ({code}); configuração: {path}",
        "Langue définie sur {name} ({code}) ; config : {path}",
        "Sprache auf {name} ({code}) gesetzt; Konfiguration: {path}",
        "Язык изменён на {name} ({code}); конфигурация: {path}",
        "Lingua impostata su {name} ({code}); configurazione: {path}"
    ),
    e!(
        "lang.unknown",
        "未知语言：{code}（可选：{list}）",
        "Unknown language: {code} (available: {list})",
        "不明な言語：{code}（選択肢：{list}）",
        "알 수 없는 언어: {code} (가능: {list})",
        "Idioma desconocido: {code} (disponibles: {list})",
        "Idioma desconhecido: {code} (disponíveis: {list})",
        "Langue inconnue : {code} (disponibles : {list})",
        "Unbekannte Sprache: {code} (verfügbar: {list})",
        "Неизвестный язык: {code} (доступно: {list})",
        "Lingua sconosciuta: {code} (disponibili: {list})"
    ),
];

pub fn t(key: &'static str) -> &'static str {
    let idx = current().index();
    for entry in TABLE {
        if entry.key == key {
            let v = entry.vals[idx];
            if !v.is_empty() {
                return v;
            }
            return entry.vals[1.min(entry.vals.len() - 1)];
        }
    }
    key
}

/// 带占位符的翻译：`tf("tui.files", &[("n", "12")])`
pub fn tf(key: &'static str, args: &[(&str, String)]) -> String {
    let mut out = t(key).to_string();
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codes() {
        assert_eq!(parse("zh"), Some(Lang::Zh));
        assert_eq!(parse("en-US"), Some(Lang::En));
        assert_eq!(parse("PT_br"), Some(Lang::Pt));
        assert_eq!(parse("klingon"), None);
    }

    #[test]
    fn table_is_complete() {
        for entry in TABLE {
            assert!(!entry.vals[0].is_empty(), "{} missing zh", entry.key);
            assert!(!entry.vals[1].is_empty(), "{} missing en", entry.key);
            for (i, v) in entry.vals.iter().enumerate() {
                assert!(!v.trim().is_empty(), "{} missing lang #{i}", entry.key);
            }
        }
    }

    #[test]
    fn fallback_works() {
        set(Lang::De);
        assert!(!t("tui.templates").is_empty());
        assert_ne!(t("tui.templates"), "tui.templates");
        set(Lang::En);
    }
}
