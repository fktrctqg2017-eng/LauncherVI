#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaqCategory {
    All,
    QuickStart,
    LauncherFeatures,
    Performance,
    Controls,
    Troubleshooting,
}

impl FaqCategory {
    pub const ALL: [(Self, &str); 6] = [
        (Self::All, "Всё"),
        (Self::QuickStart, "Установка и старт"),
        (Self::LauncherFeatures, "Функционал лаунчера"),
        (Self::Performance, "FPS и графика"),
        (Self::Controls, "Управление и геймпады"),
        (Self::Troubleshooting, "Ошибки и решения"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaqJump {
    Home,
    Engine,
    GraphicsXml,
    Controls,
    ShadersTools,
    LogsDiag,
    Appearance,
    Settings,
}

#[derive(Clone, Copy, Debug)]
pub struct FaqItem {
    pub category: FaqCategory,
    pub question: &'static str,
    pub badge: &'static str,
    pub answer: &'static str,
    pub keywords: &'static str,
    pub jump: Option<(FaqJump, &'static str)>,
}

pub const FAQ_ITEMS: &[FaqItem] = &[
    // --- QuickStart & Trust ---
    FaqItem {
        category: FaqCategory::QuickStart,
        question: "Почему при выборе папки лаунчер не видит Game или ядро (Extreme / ExtremeUtility)?",
        badge: "Установка",
        answer: "Убедитесь, что внутри указанной папки одновременно лежат исполняемый файл ядра (Extreme.exe, ExtremeUtility.exe, darner.exe или victory.exe) и основной файл игры game_scarlett_master.exe. Сама папка с игрой может находиться где угодно, а сам лаунчер — в отдельной папке «Launcher». Для Extreme.exe также нужна папка shader-replace рядом.",
        keywords: "папка game extremeutility darner scarlett не видит автопоиск установка",
        jump: Some((FaqJump::Home, "К выбору папки")),
    },
    FaqItem {
        category: FaqCategory::QuickStart,
        question: "Почему Windows Defender / антивирус может ругаться на .exe, если проект чистый?",
        badge: "Безопасность",
        answer: "Неподписанные Rust-исполняемые файлы без дорогого EV-сертификата часто получают ложные срабатывания (эвристику) в некоторых движках. Весь исходный код Extreme Launcher полностью открыт на GitHub (fktrctqg2017-eng/LauncherVI): вы сами можете проверить каждый файл или пересобрать бинарник командой cargo build --release.",
        keywords: "вирус антивирус defender virustotal троян открытый код github безопасность",
        jump: Some((FaqJump::Settings, "Открыть Настройки")),
    },
    FaqItem {
        category: FaqCategory::QuickStart,
        question: "Нужно ли запускать лаунчер от имени администратора?",
        badge: "Права",
        answer: "Сама игра работает и без прав администратора. Однако для системных твиков (приостановка фоновых служб SysMain/WSearch в Extreme Boost, фиксация таймера, изменение файла подкачки 24 ГБ и оптимизаций реестра Windows) нажмите «Запуск с правами админа» в нижней части левого меню.",
        keywords: "админ администратор права uac службы подкачка boost",
        jump: Some((FaqJump::ShadersTools, "В Оптимизацию")),
    },

    // --- Launcher Features ---
    FaqItem {
        category: FaqCategory::LauncherFeatures,
        question: "Что делают профили производительности (Auto / Low / Medium / High / Ultra / MaxFPS)?",
        badge: "Пресеты",
        answer: "• Auto — подбирает баланс FPS и качества под ваш CPU, GPU, VRAM и ОЗУ.\n• Low — максимум стабильности для карт ≤6–8 ГБ VRAM и 16 ГБ ОЗУ (540p, Low-текстуры, без FrameGen).\n• Medium — баланс качества и 60 FPS (720p, Balanced DLSS, Half Tex).\n• High / Ultra — профиль Series X (1080→1440 / 1440p, для видеокарт ≥12 ГБ VRAM).\n• MaxFPS — максимальный приоритет скорости (540p, DLSS Perf, авто FrameGen там, где это безопасно по VRAM).",
        keywords: "пресет auto low medium high ultra maxfps профиль что выбрать",
        jump: Some((FaqJump::Home, "К пресетам")),
    },
    FaqItem {
        category: FaqCategory::LauncherFeatures,
        question: "Как работает «Индивидуальная Оптимизация» и «Авто-калибровка FPS после игры»?",
        badge: "Автоматика",
        answer: "«Автоподстройка» анализирует число потоков вашего процессора, объём VRAM, производитель GPU (NVIDIA/AMD/Intel) и ОЗУ, выставляя безопасные лимиты потоков и памяти без переполнения свопа. «Авто-калибровка» после выхода из игры читает реальный геймплейный FPS и предупреждения VRAM из лога и плавно подстраивает пресет к стабильным 30+ FPS.",
        keywords: "автоподстройка автооптимизация авто-калибровка потоки fps озу vram",
        jump: Some((FaqJump::Home, "На Главную")),
    },
    FaqItem {
        category: FaqCategory::LauncherFeatures,
        question: "Где находятся сохранения игры и как сделать их резервную копию?",
        badge: "Сохранения",
        answer: "Активные сохранения хранятся в %LOCALAPPDATA%\\darner\\data\\7952987A\\saves\\0009000000000001\\00000000-0000-0000-0000-00007952987a (или в папке VIctory при выборе резервного ядра). Экспорт/импорт через игровое меню F1 использует папку Saves внутри директории игры. На Главной в блоке «Сохранения игры» есть кнопки «Открыть папку», «Копировать путь» и «Бэкап» в 1 клик.",
        keywords: "сохранения сейвы saves backup бэкап где лежат перенести",
        jump: Some((FaqJump::Home, "К сохранениям")),
    },
    FaqItem {
        category: FaqCategory::LauncherFeatures,
        question: "Что делает функция «Сохранять прогрев при обновлении сборки / ядра»?",
        badge: "Кэш 2.0",
        answer: "Раньше после замены ExtremeUtility.exe или обновления сборки игры хеш файла менялся и система снова требовала 30-минутный прогрев (preload). Теперь лаунчер проверяет готовые скомпилированные шейдеры и библиотеку пайплайнов на диске и автоматически переносит метку warmed на новое ядро. При откатах можно также включить опцию KEEP_OLD_SHADERS во вкладке «Оптимизация и кэш».",
        keywords: "прогрев preload обновлении сборки ядра сбрасывается заново warmed",
        jump: Some((FaqJump::ShadersTools, "Настроить кэш")),
    },
    FaqItem {
        category: FaqCategory::LauncherFeatures,
        question: "Зачем нужны вкладки «Графика (XML)», «ExtremeUtility» и «Темы и вид»?",
        badge: "Навигация",
        answer: "• ExtremeUtility — параметры эмуляции, DLSS, FrameGen, RT, потоков и шины памяти.\n• Графика (XML) — тонкая настройка дальности LOD, травы, отражений воды и резкости в settings.xml.\n• Темы и вид — смена системной/светлой/тёмной темы, кастомная RGB-палитра, обои и визуальные эффекты интерфейса.\n• Журналы и FPS — график времени кадра, авто-поиск причин сбоев и сбор отчёта для поддержки.",
        keywords: "вкладки навигация справка xml темы rgb обои журналы",
        jump: Some((FaqJump::Appearance, "К темам и виду")),
    },
    FaqItem {
        category: FaqCategory::Performance,
        question: "Как настроить дальность прорисовки (LOD), траву и эффекты в settings.xml?",
        badge: "Графика XML",
        answer: "Вкладка «Графика (XML)» безопасно редактирует только проверенные параметры (frameRateLimit, vSync, lodScale, grassLod, отражения воды, Motion Blur, резкость) с автоматическим созданием резервной копии .xml.launcher.bak. Файл создаётся игрой после первого запуска до главного меню.",
        keywords: "xml settings lod трава вода motion blur резкость ssr",
        jump: Some((FaqJump::GraphicsXml, "К Графике (XML)")),
    },

    // --- Performance ---
    FaqItem {
        category: FaqCategory::Performance,
        question: "Почему мерцают текстуры, бывают статтеры, кислотный цвет листвы или пересвет в помещениях?",
        badge: "Графика и статтеры",
        answer: "В Extreme Launcher 2.0 по умолчанию активны две системы исправлений: 1) «Режим без статтеров» (DARNER_PIPELINE_PREFETCH=1, PIPELINE_SIBLINGS=1, PIPELINE_WAIT_MS=4, TEXTURE_NO_WAIT=1, UPLOAD_AHEAD=1) убирает фризы подгрузки текстур и компиляции; 2) «Чистый свет и цвет» (DARNER_AMBIENT_CHROMA_SCRUB=1, NAN_SCRUB=1, WATER_LIGHT=1, AMBIENT_SPECULAR_BOUND=1, AMBIENT_HOLD=0.2, Probe Neutral=0.3) убирает кислотно-зелёные/циановые вспышки листвы, NaN-блики и пересветы. На 8 ГБ VRAM держите Текстуры = Low и FrameGen = Выкл.",
        keywords: "мерцание статтеры фризы мигание кислотный свет пересвет вспышки текстуры chroma nan_scrub prefetch",
        jump: Some((FaqJump::Engine, "Открыть ExtremeUtility")),
    },
    FaqItem {
        category: FaqCategory::Performance,
        question: "Какой реальный базовый FPS считается нормой на текущем ядре?",
        badge: "FPS",
        answer: "Базовая трансляция консольного рендера до генерации кадров даёт в среднем 12–30 FPS в зависимости от сцены и процессора. Для максимального FPS используйте прогрев кэша (Preload), разрешение сцены 540p и DLSS Performance, а также отключайте трассировку лучей (RT) и Ambient на 16 ГБ ОЗУ.",
        keywords: "мало фпс низкий fps лаги фризы 540p прелоад rt",
        jump: Some((FaqJump::Engine, "К графике ядра")),
    },
    FaqItem {
        category: FaqCategory::Performance,
        question: "Как работают Streamline, DLSS и FrameGen на RTX 20/30, RTX 40/50 и AMD/Intel?",
        badge: "GPU",
        answer: "Аппаратный DLSS FrameGen поддерживается только на RTX 40/50 с ≥10–12 ГБ VRAM. На RTX 20/30 рекомендуется DLSS + Reflex без тяжелого FrameGen; на GTX — Reflex без DLSS; на картах AMD Radeon и Intel Arc NVIDIA-хуки отключаются автоматически (при желании на поддерживаемых картах можно выбрать FSR).",
        keywords: "dlss fsr rtx amd intel gtx framegen reflex streamline",
        jump: Some((FaqJump::Engine, "Настроить DLSS")),
    },

    // --- Controls ---
    FaqItem {
        category: FaqCategory::Controls,
        question: "Как переключиться между клавиатурой+мышью, геймпадом Xbox и DualSense?",
        badge: "Ввод",
        answer: "Выберите устройство в блоке «Управление в игре» на Главной или во вкладке «Управление». В режиме геймпада клавиатурный перехват (DARNER_MNK) отключается, а при выборе DualSense автоматически настраиваются иконки PlayStation и нативный опрос HID.",
        keywords: "управление клавиатура мышь геймпад xbox dualsense переключить",
        jump: Some((FaqJump::Controls, "Открыть Управление")),
    },
    FaqItem {
        category: FaqCategory::Controls,
        question: "Что делать, если перепутаны кнопки на стороннем USB/Bluetooth геймпаде?",
        badge: "HID / Кнопки",
        answer: "Во вкладке «Управление» нажмите быстрый пресет («PS / USB», «DirectInput», «Switch Pro», «Xbox Bluetooth») или вручную подберите индексы кнопок DARNER_PAD_BUTTONS для каждого из 16 действий. Для диагностики подключённых контроллеров нажмите «Тест HID (pads)» — в консоли отобразятся все нажатия в реальном времени.",
        keywords: "кнопки перепутаны hid pads крестовина стики dualsense logitech switch",
        jump: Some((FaqJump::Controls, "Настроить кнопки")),
    },

    // --- Troubleshooting ---
    FaqItem {
        category: FaqCategory::Troubleshooting,
        question: "Ошибка при запуске: unexpected argument '--reflex' found (код 2)",
        badge: "Сбой запуска",
        answer: "Эта ошибка возникает при использовании старой сборки darner.exe или victory.exe, которая не знает флаг --reflex. В Extreme Launcher 2.0 реализовано автоматическое сканирование play --help перед запуском — лаунчер сам опускает неподдерживаемые флаги, поэтому старые и кастомные сборки запускаются без ошибок.",
        keywords: "unexpected argument reflex код 2 ошибка запуска старая сборка",
        jump: Some((FaqJump::LogsDiag, "Открыть Журналы")),
    },
    FaqItem {
        category: FaqCategory::Troubleshooting,
        question: "Вылеты 0x8007000E («Недостаточно ресурсов памяти») и «Failed to allocate»",
        badge: "Память",
        answer: "Системе не хватает виртуальной памяти (commit limit) или VRAM. Откройте вкладку «Оптимизация и кэш» и нажмите «Проверить / задать» в пункте «Умный файл подкачки (24 ГБ)», после чего перезагрузите ПК. На 16 ГБ ОЗУ также включите Low-текстуры и выключите FrameGen.",
        keywords: "0x8007000e память озу подкачка swap вылет allocate краш",
        jump: Some((FaqJump::ShadersTools, "Настроить подкачку")),
    },
    FaqItem {
        category: FaqCategory::Troubleshooting,
        question: "В логе много WARN: shader does not translate (например dbdbf36298727135) — это критично?",
        badge: "Шейдеры",
        answer: "Нет. Единичные консольные compute-шейдеры Xbox (особенно при полном прогреве) ядро намеренно пропускает с предупреждением WARN, чтобы не вешать видеодрайвер. Это не поломка ПК и не ошибка сборки.",
        keywords: "shader does not translate warn lane mask прогрев ошибки в логе",
        jump: Some((FaqJump::LogsDiag, "Анализ логов")),
    },
    FaqItem {
        category: FaqCategory::Troubleshooting,
        question: "Пропал звук в системе или в игре — может ли лаунчер отключать аудио?",
        badge: "Звук",
        answer: "Ни лаунчер, ни встроенные PowerShell-оптимизаторы не трогают аудиослужбу Windows (Audiosrv) и аудиоустройства. Если пропал звук в игре, проверьте устройство вывода по умолчанию в микшере Windows до старта игры и наличие системных библиотек DirectX / XAudio, либо перезапустите игру с активным окном.",
        keywords: "звук пропал аудио нет звука колонки наушники audiosrv",
        jump: None,
    },
    FaqItem {
        category: FaqCategory::Troubleshooting,
        question: "Игра не запускается после смены настроек — зачем нужен «Аварийный запуск (Safe Mode)»?",
        badge: "Safe Mode",
        answer: "Аварийный запуск (Safe Mode) на Главной стартует игру с минимальными безопасными параметрами (без DLSS/FG, без RT, без разгона и тяжёлых VRAM-флагов), НЕ затирая ваш сохранённый профиль. Удобно для проверки: если в Safe Mode игра стартует, значит дело в одном из включённых графических твиков. Также конфиг можно сохранить и передать другу через «Экспорт / Импорт профиля (.gta6profile.json)».",
        keywords: "safe mode аварийный запуск вылет настройки профиль экспорт импорт gta6profile",
        jump: Some((FaqJump::Home, "На Главную")),
    },
    FaqItem {
        category: FaqCategory::LauncherFeatures,
        question: "Как проверить подлинность сборки (SHA-256 паспорт) и переключать каналы OTA (Stable / Beta)?",
        badge: "Безопасность",
        answer: "В Настройках в блоке «Безопасность и целостность (SHA-256)» лаунчер за секунду считает локальные SHA-256 контрольные суммы бинарников и проверяет ключевые файлы игры (game_scarlett_master.exe, D3D12, .rpf), а также формирует готовый «SHA-256 паспорт» в буфер обмена. Там же выбирается канал обновлений OTA: «Стабильные (Stable)» или «Beta и тесты» (при наличии checksums.txt или sha256 в релизе бинарник дополнительно сверяется по SHA-256 перед заменой).",
        keywords: "sha256 паспорт доверия безопасность вирус проверка файлов ota beta stable checksum",
        jump: Some((FaqJump::Settings, "Открыть Настройки")),
    },
    FaqItem {
        category: FaqCategory::LauncherFeatures,
        question: "Как пользоваться менеджером модов (Game\\mods) и встроенной установкой CptnTrainer?",
        badge: "Моды и CptnTrainer",
        answer: "Во вкладке «Оптимизация, кэш и моды -> Моды, SDK и утилиты» можно загружать официальные SDK (DLSS, FSR 3/4, MFG Unlocker, D3D12Core) и управлять .rpf / .dll / .ini модами в Game\\mods\\ (кнопки Вкл/Выкл переименовывают файл в .disabled без удаления). Для внешнего трейнера CptnTrainer на Главной вкладке есть кнопка «Активировать трейнер» / «Деактивировать»: лаунчер сам копирует CptnTrainer-Injector.exe и CptnTrainer.dll в Game\\CptnTrainer\\ (открытие в игре: F5 или RB + A), а при отключении безопасно переносит файлы в CptnTrainer.disabled.",
        keywords: "моды mods rpf dll mfg unlocker fsr dlss d3d12 cptntrainer трейнер читы f5 rb+a",
        jump: Some((FaqJump::ShadersTools, "К модам и SDK")),
    },
    FaqItem {
        category: FaqCategory::LauncherFeatures,
        question: "Что даёт «Режим эксперта» и вкладка «Экспериментально»?",
        badge: "Эксперт",
        answer: "Включается в Настройках после 5-секундного окна предупреждения о рисках и ответственности пользователя. Открывает боковую вкладку «Экспериментально» с полным контролем низкоуровневых флагов ядра (HDR, Shadow Lift, Texture MIP Bias, MFG Unlocker / RTX 40+, аппаратный RT, Async Submit, ручной VRAM-лимит, D3D12 DRED, настройка оверлея F3) и прямым редактором любых DARNER_* переменных с предпросмотром CLI-команды запуска.",
        keywords: "режим эксперта экспериментально expert hdr mfg dred overlay f3 darner_ extra",
        jump: Some((FaqJump::Settings, "К настройкам эксперта")),
    },
];

pub fn filter_faq(category: FaqCategory, query: &str) -> Vec<&'static FaqItem> {
    let q = query.trim().to_ascii_lowercase();
    FAQ_ITEMS
        .iter()
        .filter(|item| category == FaqCategory::All || item.category == category)
        .filter(|item| {
            if q.is_empty() {
                return true;
            }
            item.question.to_ascii_lowercase().contains(&q)
                || item.answer.to_ascii_lowercase().contains(&q)
                || item.keywords.to_ascii_lowercase().contains(&q)
                || item.badge.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faq_filters_by_category_and_search_query() {
        assert_eq!(filter_faq(FaqCategory::All, "").len(), FAQ_ITEMS.len());
        let mem = filter_faq(FaqCategory::Troubleshooting, "0x8007000e");
        assert_eq!(mem.len(), 1);
        assert!(mem[0].question.contains("0x8007000E"));

        let save_hits = filter_faq(FaqCategory::All, "сохранения");
        assert!(!save_hits.is_empty());
        let preload_hits = filter_faq(FaqCategory::LauncherFeatures, "прогрев");
        assert!(!preload_hits.is_empty());
    }
}
