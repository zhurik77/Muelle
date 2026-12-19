import { invoke } from "@tauri-apps/api/core";
import { CREDIT, PRODUCT } from "./brand";
import { Spectrum } from "./Spectrum";
import { useEffect, useState } from "react";
import { NookFiles, NookMedia } from "./NookModules";

const modules = ["home", "media", "files", "timer", "note"] as const;
type Module = typeof modules[number];
type Page = "control" | "notifications" | "plugins" | "windows" | "settings";
export type NookProps = {
  ru: boolean;
  close: () => void;
  go: (page: Page) => void;
  filesRequest?: number;
  musicRequest?: number;
};

const storageKey = "muelle.nook.v1";
const noteLimit = 2000;
const durations = [15, 25, 45, 60];
type Timer = { duration: number; remaining: number; deadline: number | null };
type Prefs = {
  order: Module[]; hidden: Module[]; active: Module;
  timer: Timer; note: string; utc: boolean;
};
type Edit = (patch: Partial<Prefs>) => void;
const fresh = (minutes: number): Timer => ({ duration: minutes * 60, remaining: minutes * 60, deadline: null });

function validatedTimer(value: Partial<Timer> | undefined): Timer {
  const { duration, remaining, deadline } = value ?? {};
  if (typeof duration !== "number" || !durations.includes(duration / 60)) return fresh(25);
  if (typeof remaining !== "number" || !Number.isInteger(remaining) || remaining < 0 || remaining > duration) return fresh(25);
  if (deadline !== null && (typeof deadline !== "number" || !Number.isSafeInteger(deadline)
    || deadline < 0 || deadline > Date.now() + duration * 1000)) return fresh(25);
  return { duration, remaining, deadline };
}

export function parsePrefs(raw: string | null): Prefs {
  const defaults: Prefs = {
    order: [...modules], hidden: [], active: "home", timer: fresh(25), note: "", utc: false,
  };
  if (!raw || raw.length > 32768) return defaults;
  try {
    const saved = JSON.parse(raw);
    if (!saved || typeof saved !== "object") return defaults;
    const valid = (value: unknown): value is Module => modules.some(m => m === value);
    const order: Module[] = Array.isArray(saved.order)
      ? [...new Set<Module>([...saved.order.filter(valid), ...modules])] : defaults.order;
    const requested = order.filter(m => Array.isArray(saved.hidden) && saved.hidden.includes(m));
    const hidden = requested.length === order.length ? [] : requested;
    const active = valid(saved.active) && !hidden.includes(saved.active)
      ? saved.active : order.find(m => !hidden.includes(m)) ?? "home";
    return {
      order, hidden, active, timer: validatedTimer(saved.timer),
      note: typeof saved.note === "string" ? saved.note.slice(0, noteLimit) : "",
      utc: saved.utc === true,
    };
  } catch {
    return defaults;
  }
}

function load() {
  try {
    return parsePrefs(window.localStorage.getItem(storageKey));
  } catch {
    return parsePrefs(null);
  }
}

export function moveModule(prefs: Prefs, id: Module, dir: 1 | -1): Prefs {
  const from = prefs.order.indexOf(id);
  const to = from + dir;
  if (to < 0 || to >= prefs.order.length) return prefs;
  const order = prefs.order.map((item, index) =>
    index === from ? prefs.order[to] : index === to ? id : item);
  return { ...prefs, order };
}

export function toggleModule(prefs: Prefs, id: Module): Prefs {
  const hide = !prefs.hidden.includes(id);
  const hidden = hide ? [...prefs.hidden, id] : prefs.hidden.filter(m => m !== id);
  const first = prefs.order.find(m => !hidden.includes(m));
  if (!first) return prefs;
  return { ...prefs, hidden, active: hidden.includes(prefs.active) ? first : prefs.active };
}

export const secondsLeft = (timer: Timer, now: number) => timer.deadline === null ? timer.remaining
  : Math.min(timer.duration, Math.max(0, Math.ceil((timer.deadline - now) / 1000)));

export function playPause(timer: Timer, now: number): Timer {
  const left = secondsLeft(timer, now);
  if (timer.deadline !== null && left > 0) return { ...timer, remaining: left, deadline: null };
  return { ...timer, remaining: left || timer.duration, deadline: now + (left || timer.duration) * 1000 };
}

const clock = (s: number) => [Math.floor(s / 60), s % 60].map(n => String(n).padStart(2, "0")).join(":");
const names = (ru: boolean): Record<Module, string> => ru
  ? { home: "Сегодня", media: "Музыка", files: "Файлы", timer: "Таймер", note: "Заметка" }
  : { home: "Today", media: "Media", files: "Files", timer: "Timer", note: "Note" };

const paths = {
  home: "M5 3h4q2 0 2 2v4q0 2-2 2H5q-2 0-2-2V5q0-2 2-2ZM15 4h6v6h-6zM4 15h6v6H4zM15 15h6v6h-6z",
  media: "M9 17V6l11-3v12M9 10l11-3m-11 10a3.5 2.8 0 1 1-7 1 3.5 2.8 0 0 1 7-1Zm11-2a3.5 2.8 0 1 1-7 1 3.5 2.8 0 0 1 7-1Z",
  files: "M2 7q0-3 3-3h4l3 3h7q3 0 3 3v7q0 3-3 3H5q-3 0-3-3ZM2 10h20",
  timer: "M20.5 13.5A8.5 8.5 0 1 1 12 5a8.5 8.5 0 0 1 8.5 8.5ZM12 13.5l4-4M9 2h6m-3 0v3m6 2 2-2",
  note: "M12 4H6q-3 0-3 3v11q0 3 3 3h11q3 0 3-3v-6m-11 3 1-4L19 2l3 3-9 9-4 1Z",
  customize: "M3 7h3m5 0h10M3 17h10m5 0h3M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0Zm7 10a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0Z",
  close: "m6 6 12 12M6 18 18 6",
  done: "m4 12 5 5L20 6",
  mission: "M2 5h12v8H2zm16 0h4v8h-4zM2 17h5v3H2zm9 0h11v3H11z",
  windows: "M7 8h14v12H7zM3 16V4h14M7 12h14",
  notifications: "M5 10a7 7 0 0 1 14 0v3l2 4H3l2-4zM10 20q2 2 4 0M12 2v1",
  control: "M5 3h14a4 4 0 0 1 0 8H5a4 4 0 0 1 0-8Zm0 10h14a4 4 0 0 1 0 8H5a4 4 0 0 1 0-8ZM6 7h.5m11 10h.5",
  plugins: "M4 4h6a2.5 2.5 0 1 1 5 0h5v6a2.5 2.5 0 1 0 0 5v5h-5a2.5 2.5 0 1 0-5 0H4v-5a2.5 2.5 0 1 0 0-5z",
  settings: "M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2M5 19l2-2M17 7l2-2M19 12a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-4 0a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z",
  up: "m6 15 6-6 6 6",
  down: "m6 9 6 6 6-6",
  reset: "M4 11a8 8 0 1 1 2 7M4 5v6h6",
};

function Icon({ name }: { name: keyof typeof paths }) {
  return <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>;
}

type Shared = { ru: boolean; prefs: Prefs; edit: Edit };
type HomeProps = Shared & { now: number; go: NookProps["go"]; mission: () => void };

function Today({ ru, prefs, edit, now, go, mission }: HomeProps) {
  const date = new Date(now);
  const zone = prefs.utc ? "UTC" : undefined;
  const time = (timeZone?: string) => date.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", timeZone });
  const calendar = { timeZone: zone, weekday: "long", day: "numeric", month: "long" } as const;
  const toggle = prefs.utc ? (ru ? "Местное время" : "Show local time") : (ru ? "Показать UTC" : "Show UTC");
  const actions: [Page | "mission", string][] = [
    ["mission", "Mission Control"], ["windows", ru ? "Окна" : "Windows"],
    ["control", ru ? "Управление" : "Control Center"], ["notifications", ru ? "Уведомления" : "Notifications"],
    ["plugins", ru ? "Плагины" : "Plugins"], ["settings", ru ? "Настройки" : "Settings"],
  ];
  return <div className="nook-home">
    <button className="nook-clock" aria-label={toggle} title={toggle} onClick={() => edit({ utc: !prefs.utc })}>
      <strong>{time(zone)}</strong>
      <span>{date.toLocaleDateString(ru ? "ru-RU" : "en-GB", calendar)}</span>
      <svg viewBox="0 0 240 136" preserveAspectRatio="none" aria-hidden="true">
        <circle cx="165" cy="50" r="20" fill="#ffdbad"/>
        <path d="M0 64Q28 58 54 68L100 53 130 71 180 56 226 39 240 42V140H0Z" fill="#805691"/>
        <path d="M0 38L46 58 71 61 108 81 146 69 175 79 218 63 240 60V140H0Z" fill="#493d78"/>
        <path d="M0 86Q48 56 90 84T170 88L212 70 240 77V140H0Z" fill="#262950"/>
        <path d="M0 75Q65 117 123 99T240 84V140H0Z" fill="#12172d"/>
      </svg>
      <small>{prefs.utc ? (ru ? "Местное" : "Local") : "UTC"} {time(prefs.utc ? undefined : "UTC")}</small>
      {prefs.utc && <b>UTC</b>}
    </button>
    <div className="nook-links">{actions.map(([key, label]) =>
      <button key={key} aria-label={label} data-action={key} onClick={key === "mission" ? mission : () => go(key)}>
        <Icon name={key}/>{label}
      </button>)}</div>
  </div>;
}

function Focus({ ru, prefs, edit, now }: Shared & { now: number }) {
  const { timer } = prefs;
  const left = secondsLeft(timer, now);
  const active = timer.deadline !== null && left > 0;
  const start = active ? (ru ? "Пауза" : "Pause") : left && left !== timer.duration
    ? (ru ? "Продолжить" : "Resume") : (ru ? "Начать" : "Start");
  const reset = ru ? "Сбросить" : "Reset";
  return <div className="nook-timer">
    <div className="nook-dial">
      <svg viewBox="0 0 100 100" aria-hidden="true">
        <circle cx="50" cy="50" r="47" fill="none" stroke="#262629" strokeWidth="3"/>
        <circle cx="50" cy="50" r="47" fill="none" stroke="#ffa545" strokeWidth="3" strokeLinecap="round"
          pathLength="100" strokeDasharray="100" strokeDashoffset={100 * (1 - left / timer.duration)}/>
      </svg>
      <time>{clock(left)}</time>
    </div>
    <div className="nook-time-controls">
      <strong>{left ? (ru ? "Фокусирование" : "Focus session") : (ru ? "Время вышло" : "Time’s up")}</strong>
      <div className="nook-presets">{durations.map(n =>
        <button key={n} disabled={active} aria-pressed={timer.duration === n * 60} aria-label={n + (ru ? " мин" : " min")}
          onClick={() => edit({ timer: fresh(n) })}>{n}</button>)}</div>
      <div className="nook-time-actions">
        <button onClick={() => edit({ timer: playPause(timer, Date.now()) })}>{start}</button>
        <button aria-label={reset} title={reset} onClick={() => edit({ timer: fresh(timer.duration / 60) })}><Icon name="reset"/></button>
      </div>
    </div>
  </div>;
}

function Customize({ ru, prefs, edit }: Shared) {
  const labels = names(ru);
  return <div className="nook-config">{prefs.order.map((m, i) => {
    const name = labels[m];
    const visible = !prefs.hidden.includes(m);
    const toggle = visible ? (ru ? "Скрыть" : "Hide") : (ru ? "Показать" : "Show");
    const up = ru ? "Выше · " + name : "Move " + name + " up";
    const down = ru ? "Ниже · " + name : "Move " + name + " down";
    return <div key={m}>
      <Icon name={m}/><strong>{name}</strong>
      <button disabled={!i} aria-label={up} title={up} onClick={() => edit(moveModule(prefs, m, -1))}><Icon name="up"/></button>
      <button disabled={i === modules.length - 1} aria-label={down} title={down}
        onClick={() => edit(moveModule(prefs, m, 1))}><Icon name="down"/></button>
      <button role="switch" aria-label={toggle + " " + name} aria-checked={visible}
        disabled={visible && prefs.hidden.length === modules.length - 1}
        onClick={() => edit(toggleModule(prefs, m))}><span/></button>
    </div>;
  })}</div>;
}

export function Nook({ ru, close, go, filesRequest, musicRequest }: NookProps) {
  const [prefs, setPrefs] = useState(load);
  const [now, setNow] = useState(Date.now);
  const [editing, configure] = useState(false);
  const [incoming, setIncoming] = useState<Module|null>(
    filesRequest ? "files" : musicRequest ? "media" : null
  );
  const [error, setError] = useState("");
  useEffect(() => {
    const tick = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(tick);
  }, []);
  useEffect(() => {
    if (filesRequest || musicRequest) {
      configure(false);
      setIncoming(filesRequest ? "files" : "media");
    } else setIncoming(null);
  }, [filesRequest, musicRequest]);

  const edit: Edit = patch => {
    const next = { ...prefs, ...patch };
    setPrefs(next);
    try {
      window.localStorage.setItem(storageKey, JSON.stringify(next));
      setError("");
    } catch {
      setError(ru ? "Не удалось сохранить изменения" : "Changes could not be saved");
    }
  };
  const labels = names(ru);
  const active = incoming ?? prefs.active;
  const select = (m: Module) => {
    // A native drop can reveal a hidden shelf for this visit only.
    if (prefs.hidden.includes(m)) return;
    configure(false);
    setIncoming(null);
    edit({ active: m });
  };
  const mission = async () => {
    try { await invoke("open_mission_control"); }
    catch { setError(ru ? "Не удалось открыть Mission Control" : "Could not open Mission Control"); }
  };
  const shared = { ru, prefs, edit };
  const customize = editing ? (ru ? "Готово" : "Done") : (ru ? "Настроить" : "Customize");
  const dismiss = ru ? "Закрыть" : "Close";
  const left = secondsLeft(prefs.timer, now);
  const notice = prefs.timer.deadline !== null && left === 0;
  return <main className="nook" lang={ru ? "ru" : "en"}>
    <header>
      <nav aria-label={ru ? "Модули" : "Modules"}>
        {prefs.order.filter(m => !prefs.hidden.includes(m) || m === active).map(m => {
          const selected = !editing && active === m;
          return <button key={m} data-module={m} title={labels[m]} aria-label={labels[m]}
            aria-pressed={selected} onClick={() => select(m)}>
            <Icon name={m}/>{selected && <span>{labels[m]}</span>}
          </button>;
        })}
      </nav>
      <button className="nook-customize" title={customize} aria-label={customize} aria-pressed={editing}
        onClick={() => { configure(!editing); setIncoming(null); }}>
        <Icon name={editing ? "done" : "customize"}/>{editing && customize}
      </button>
      <button className="nook-close" title={dismiss} aria-label={dismiss} onClick={close}><Icon name="close"/></button>
    </header>
    <section className="nook-body" key={editing ? "edit" : active}>
      {editing ? <Customize {...shared}/> :
        active === "home" ? <Today {...shared} now={now} go={go} mission={mission}/> :
        active === "media" ? <Spectrum ru={ru}><NookMedia ru={ru}/></Spectrum> :
        active === "files" ? <NookFiles ru={ru}/> :
        active === "timer" ? <Focus {...shared} now={now}/> :
        <textarea maxLength={noteLimit} value={prefs.note} aria-label={labels.note} autoFocus
          placeholder={ru ? "Быстрая заметка…" : "Quick note…"}
          onChange={e => edit({ note: e.currentTarget.value.slice(0, noteLimit) })}/>}
    </section>
    <footer>
      {error ? <span role="alert">{error}</span> : editing
        ? <span>{ru ? "Выберите модули и их порядок" : "Choose modules and arrange them"}</span>
        : active === "note" ? <span>{ru ? "На этом ПК" : "On this PC"} · {prefs.note.length} / {noteLimit}</span>
        : active === "timer" ? <span>{ru ? "Таймер продолжит отсчёт после закрытия" : "Keeps time when closed"}</span>
        : <span className="tempo-signature"><img alt="" src="/docktempo.svg"/><strong>{PRODUCT}</strong> · {CREDIT}</span>}
      {prefs.timer.deadline !== null && !prefs.hidden.includes("timer") && !editing &&
        <button onClick={() => select("timer")}><Icon name="timer"/>
          {notice ? (ru ? "Время вышло" : "Time’s up") : clock(left)}</button>}
    </footer>
  </main>;
}
