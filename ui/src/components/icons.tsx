import {
    Ban,
    ChartColumn,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    CircleArrowUp,
    CirclePlay,
    CircleQuestionMark,
    Coins,
    Code,
    Copy,
    ExternalLink,
    Eye,
    EyeOff,
    Flame,
    Gamepad2,
    Gift,
    GripVertical,
    Hourglass,
    Link2Off,
    Lock,
    MessageSquare,
    PackageOpen,
    LogIn,
    LogOut,
    Minus,
    MonitorPlay,
    Pause,
    PanelBottom,
    Pin,
    Play,
    Plus,
    RotateCw,
    Scale,
    Search,
    SkipForward,
    SlidersVertical,
    Star,
    Terminal,
    TimerOff,
    Trash,
    TriangleExclamationPoint,
    Trophy,
    X,
    type LucideIcon,
} from 'lucide-react';

/** The glyphs the interface uses, all from one family (Lucide), so a new one
 *  never brings a second drawing style. The names are the interface's own, so
 *  a page asks for what a mark means, not for what it looks like. */
const icons = {
    now: CirclePlay,
    drops: Gift,
    games: Gamepad2,
    points: Coins,
    logs: Terminal,
    settings: SlidersVertical,
    alert: TriangleExclamationPoint,
    ban: Ban,
    beforeDrops: Star,
    chart: ChartColumn,
    chat: MessageSquare,
    check: Check,
    chest: PackageOpen,
    chevronDown: ChevronDown,
    chevronLeft: ChevronLeft,
    chevronRight: ChevronRight,
    copy: Copy,
    endsSoon: Hourglass,
    externalLink: ExternalLink,
    grip: GripVertical,
    help: CircleQuestionMark,
    hide: EyeOff,
    license: Scale,
    login: LogIn,
    logout: LogOut,
    minus: Minus,
    next: SkipForward,
    pause: Pause,
    pin: Pin,
    play: Play,
    plus: Plus,
    refresh: RotateCw,
    search: Search,
    show: Eye,
    source: Code,
    streak: Flame,
    stream: MonitorPlay,
    tooLate: TimerOff,
    trash: Trash,
    tray: PanelBottom,
    trophy: Trophy,
    unlinked: Link2Off,
    update: CircleArrowUp,
    waits: Lock,
    x: X,
} satisfies Record<string, LucideIcon>;

/** The name of a glyph in the set above. A typo is a type error, not an empty
 *  box on screen. */
export type IconName = keyof typeof icons;

/** Every glyph is drawn at this stroke, so no mark looks heavier than another. */
export const iconStroke = 1.7;

/** Icon renders one of the interface glyphs. It is decorative: the control or
 *  the text beside it carries the name. */
export function Icon({ name, className = 'size-4' }: { name: IconName; className?: string }) {
    const Glyph = icons[name];

    return <Glyph strokeWidth={iconStroke} aria-hidden className={`shrink-0 ${className}`} />;
}
