import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

type Props = { ru: boolean; close: () => void };
type NetworkIssue = "offline" | "local" | "airplane";
type Snapshot = {
  cpu: number | null;
  ram: number | null;
  battery: number | null;
  up: string;
  down: string;
  network: NetworkIssue | "Wi-Fi" | "Ethernet";
  plugins: string[];
};
type Notice = { id: number; at: number; app: string; title: string; body: string };
type Alert = { id: "cpu" | "ram" | "battery" | "plugins" | NetworkIssue; at: number; value: number | null };
type Widgets = { clock: boolean; calendar: boolean; system: boolean; utc: boolean };
type Feed = { snapshot: Snapshot | null; alerts: Alert[]; unavailable: boolean };

const storageKey = "muelle.notification-center.widgets.v1";
const locale = (ru: boolean) => ru ? "ru-RU" : "en-GB";
const time = (date: Date, utc = false) => date.toLocaleTimeString("en-GB", {
  hour: "2-digit", minute: "2-digit", timeZone: utc ? "UTC" : undefined,
});

export function widgetSettings(raw: string | null): Widgets {
  const defaults = { clock: true, calendar: true, system: true, utc: false };
  try {
    const saved = raw && JSON.parse(raw);
    if (!saved) return defaults;
    const choice = (key: keyof Widgets) => typeof saved[key] === "boolean" ? saved[key] : defaults[key];
    return { clock: choice("clock"), calendar: choice("calendar"), system: choice("system"), utc: choice("utc") };
  } catch {
    return defaults;
  }
}

function readWidgets() {
  try {
    return widgetSettings(typeof window === "undefined" ? null : window.localStorage.getItem(storageKey));
  } catch {
    return widgetSettings(null);
  }
}

export function alertEvents(snapshot: Snapshot, existing: Alert[], now: number, lastCount?: number): Alert[] {
  const { cpu, ram, battery, plugins, network } = snapshot;
  const active = (id: Alert["id"], value: number | null) => ({
    id, value, at: existing.find(event => event.id === id)?.at ?? now,
  });
  const pluginChange = lastCount != null && plugins.length !== lastCount;
  return [
    ...(battery != null && battery <= 20 ? [active("battery", battery)] : []),
    ...(ram != null && ram >= 90 ? [active("ram", ram)] : []),
    ...(cpu != null && cpu >= 90 ? [active("cpu", cpu)] : []),
    ...(network === "offline" || network === "local" || network === "airplane" ? [active(network, null)] : []),
    ...(pluginChange ? [{ id: "plugins" as const, value: plugins.length, at: now }]
      : existing.filter(event => event.id === "plugins")),
  ];
}

// Keep only the previous count between panel visits. Never persist message
// text, notification identifiers or plugin output to disk.
let previousCount: number | undefined;
function useFeed() {
  const [feed, setFeed] = useState<Feed>({ snapshot: null, alerts: [], unavailable: false });
  const [notices, setNotices] = useState<Notice[] | null>();
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let generation = 0;
    let metricsTimer: number;
    let messageTimer: number;
    const pause = () => {
      generation++;
      window.clearTimeout(metricsTimer);
      window.clearTimeout(messageTimer);
      setNotices(undefined);
    };
    const resume = () => {
      pause();
      if (document.hidden || !document.hasFocus()) return;
      const current = generation;
      const metrics = async () => {
        const snapshot = await invoke<Snapshot>("center_snapshot").catch(() => null);
        if (generation !== current) return;
        const date = new Date();
        const lastCount = previousCount;
        if (snapshot) previousCount = snapshot.plugins.length;
        setNow(date);
        setFeed(old => ({
          snapshot, unavailable: !snapshot,
          alerts: snapshot ? alertEvents(snapshot, old.alerts, date.getTime(), lastCount) : [],
        }));
        metricsTimer = window.setTimeout(metrics, 3000);
      };
      const messages = async () => {
        const rows = await invoke<Notice[] | null>("center_notices").catch(() => null);
        if (generation !== current) return;
        setNotices(rows);
        if (rows) messageTimer = window.setTimeout(messages, 15000);
      };
      void metrics();
      void messages();
    };
    resume();
    window.addEventListener("focus", resume);
    window.addEventListener("blur", pause);
    document.addEventListener("visibilitychange", resume);
    return () => {
      pause();
      window.removeEventListener("focus", resume);
      window.removeEventListener("blur", pause);
      document.removeEventListener("visibilitychange", resume);
    };
  }, []);
  return { ...feed, notices, now };
}

export function monthGrid(date: Date) {
  const month = date.getMonth();
  const year = date.getFullYear();
  const offset = (new Date(year, month, 1).getDay() + 6) % 7;
  const days = new Date(year, month + 1, 0).getDate();
  return Array.from({ length: 42 }, (_, day) => day >= offset && day < offset + days ? day - offset + 1 : null);
}

type WidgetProps = { now: Date; ru: boolean };
function Calendar({ now, ru }: WidgetProps) {
  const [offset, setOffset] = useState(0);
  const date = new Date(now.getFullYear(), now.getMonth() + offset, 1);
  const title = date.toLocaleDateString(locale(ru), { month: "long", year: "numeric" }).replace(" г.", "");
  const weekdays = ru ? ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"] : ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
  return <section className="nc-card nc-calendar">
    <div className="nc-row">
      <button type="button" aria-label={ru ? "Предыдущий месяц" : "Previous month"}
        onClick={() => setOffset(offset - 1)}>‹</button>
      <b aria-live="polite">{title}</b>
      <button type="button" aria-label={ru ? "Следующий месяц" : "Next month"}
        onClick={() => setOffset(offset + 1)}>›</button>
    </div>
    <div className="nc-grid">
      {weekdays.map(day => <b key={day}>{day}</b>)}
      {monthGrid(date).map((day, i) => <span key={i}
        aria-current={offset === 0 && day === now.getDate() ? "date" : undefined}>{day}</span>)}
    </div>
    <button className="nc-today" type="button" onClick={() => setOffset(0)}>{ru ? "Сегодня" : "Today"}</button>
  </section>;
}

function Clock({ now, utc, swap, ru }: WidgetProps & { utc: boolean; swap: () => void }) {
  const hours = utc ? now.getUTCHours() : now.getHours();
  const minutes = utc ? now.getUTCMinutes() : now.getMinutes();
  const local = ru ? "Местное" : "Local";
  return <button type="button" className="nc-card nc-clock" onClick={swap}
    title={ru ? "Поменять часовые пояса местами" : "Swap time zones"}>
    <svg aria-hidden="true" viewBox="0 0 100 100" width="100" height="100" strokeLinecap="round">
      <circle cx="50" cy="50" r="49" fill="var(--nc-dial)" />
      {Array.from({ length: 12 }, (_, i) =>
        <path key={i} d="M50 8v4" stroke="currentColor" opacity={i % 3 ? 0.4 : 0.9} strokeWidth="2"
          transform={"rotate(" + i * 30 + " 50 50)"} />)}
      <path d="M50 51V27" stroke="currentColor" strokeWidth="5"
        transform={"rotate(" + (hours * 30 + minutes / 2) + " 50 50)"} />
      <path d="M50 51V18" stroke="currentColor" strokeWidth="3"
        transform={"rotate(" + minutes * 6 + " 50 50)"} />
      <circle cx="50" cy="50" r="3" fill="#ff9f0a" />
    </svg>
    <strong>{time(now, utc)}</strong>
    <span>{utc ? "UTC" : local}</span>
    <span>{utc ? local : "UTC"} <b>{time(now, !utc)}</b></span>
  </button>;
}

function Gauge({ value, label, tint }: { value: number | null; label: string; tint: string }) {
  return <div className="nc-gauge">
    <svg viewBox="0 0 48 48" width="48" height="48" aria-hidden="true" fill="none" strokeWidth="4">
      <circle cx="24" cy="24" r="21" stroke="var(--line)" />
      {value != null && <circle cx="24" cy="24" r="21" stroke={tint} strokeLinecap="round"
        pathLength="100" strokeDasharray={value + " 100"} transform="rotate(-90 24 24)" />}
    </svg>
    <b>{value == null ? "—" : Math.round(value) + "%"}</b><span>{label}</span>
  </div>;
}

function SystemWidget({ ru, snapshot }: { ru: boolean; snapshot: Snapshot | null }) {
  return <section className="nc-card nc-system">
    <Gauge value={snapshot?.cpu ?? null} label={ru ? "ЦП" : "CPU"} tint="var(--accent)" />
    <Gauge value={snapshot?.ram ?? null} label={ru ? "Память" : "Memory"} tint="#af69eb" />
    {snapshot?.battery != null && <Gauge value={snapshot.battery} label={ru ? "Заряд" : "Battery"}
      tint={snapshot.battery <= 20 ? "#ff9f0a" : "#31ba67"} />}
    <div className="nc-network">
      <span>{snapshot?.network === "Wi-Fi" || snapshot?.network === "Ethernet" ? snapshot.network
        : ru ? "Скорость сети" : "Network speed"}</span>
      <b>↓ {snapshot?.down || "—"}</b>
      <b>↑ {snapshot?.up || "—"}</b>
    </div>
  </section>;
}

function EventList({ ru, alerts, notices, now }: WidgetProps & { alerts: Alert[]; notices?: Notice[] | null }) {
  const [hidden, setHidden] = useState<string[]>([]);
  const names = ru ? {
    battery: "Низкий заряд", ram: "Память занята", cpu: "Высокая нагрузка на ЦП", plugins: "Активных плагинов",
    offline: "Нет подключения к сети", airplane: "Включён режим полёта", local: "Wi-Fi без доступа в интернет",
  } : {
    battery: "Low battery", ram: "Memory in use", cpu: "High CPU usage", plugins: "Active plugins",
    offline: "Network disconnected", airplane: "Airplane mode enabled", local: "Wi-Fi has no internet access",
  };
  const local = alerts.map(({ id, at, value }) => ({
    id, at, app: "DockTempo", body: "",
    title: value == null ? names[id] : names[id] + " · " + Math.round(value) + (id === "plugins" ? "" : "%"),
  }));
  const rows = [...local, ...(notices ?? [])]
    .filter(row => !hidden.includes(row.id + "-" + row.at))
    .sort((a, b) => b.at - a.at);
  if (!rows.length) return <div className="nc-empty">
    {notices ? (ru ? "Нет новых уведомлений" : "No new notifications")
      : (ru ? "Нет предупреждений DockTempo" : "No DockTempo alerts")}
    {notices === null && <small>{ru ? "Сообщения приложений доступны в Windows" : "View app messages in Windows"}</small>}
  </div>;
  return <div className="nc-events">
    {rows.map(row => {
      const key = row.id + "-" + row.at;
      const date = new Date(row.at);
      const today = now.toDateString() === date.toDateString();
      return <article className="nc-card nc-notice" key={key}>
        <div className="nc-row">
          <strong dir="auto">{row.app || "Windows"}</strong>
          <time dateTime={date.toISOString()}>
            {today ? "" : date.toLocaleDateString(locale(ru), { month: "short", day: "numeric" }) + " · "}{time(date)}
          </time>
          <button type="button" aria-label={ru ? "Скрыть в DockTempo" : "Hide in DockTempo"}
            onClick={() => setHidden(ids => [...ids.slice(-39), key])}>×</button>
        </div>
        <b dir="auto">{row.title}</b>
        {row.body && <div dir="auto">{row.body}</div>}
      </article>;
    })}
  </div>;
}

export function NotificationCenter({ ru, close }: Props) {
  const { now, snapshot, alerts, notices, unavailable } = useFeed();
  const [widgets, setWidgets] = useState(readWidgets);
  const [editing, setEditing] = useState(false);
  const [volatile, setVolatile] = useState(false);
  const [openFailed, setOpenFailed] = useState(false);
  function toggle(key: keyof Widgets) {
    const next = { ...widgets, [key]: !widgets[key] };
    setWidgets(next);
    try {
      window.localStorage.setItem(storageKey, JSON.stringify(next));
      setVolatile(false);
    } catch {
      setVolatile(true);
    }
  }
  async function showWindows() {
    try {
      await invoke("center_action", { action: "notifications" });
      close();
    } catch {
      setOpenFailed(true);
    }
  }
  const labels = ru ? { clock: "Часы", calendar: "Календарь", system: "Система" }
    : { clock: "Clock", calendar: "Calendar", system: "System" };
  return <div className="nc-panel">
    <div className="nc-row nc-head">
      <strong>{ru ? "Виджеты" : "Widgets"}</strong>
      <button type="button" aria-expanded={editing} onClick={() => setEditing(!editing)}>
        {editing ? (ru ? "Готово" : "Done") : (ru ? "Изменить" : "Edit")}
      </button>
    </div>
    {editing && <div className="nc-editor">
      {(["calendar", "clock", "system"] as const).map(key =>
        <button key={key} type="button" aria-pressed={widgets[key]} onClick={() => toggle(key)}>
          {widgets[key] ? "✓ " : "+ "}{labels[key]}
        </button>)}
    </div>}
    {volatile && <small role="status">{ru ? "Изменения действуют до закрытия" : "Changes apply to this session only"}</small>}
    <div className="nc-widgets">
      {widgets.calendar && <Calendar ru={ru} now={now} />}
      {widgets.clock && <Clock ru={ru} now={now} utc={widgets.utc} swap={() => toggle("utc")} />}
      {widgets.system && <SystemWidget ru={ru} snapshot={snapshot} />}
    </div>
    <div className="nc-row nc-head">
      <strong>{ru ? "События" : "Activity"}</strong>
      <button type="button" onClick={showWindows}>
        {ru ? "Уведомления Windows" : "Windows notifications"} <span aria-hidden="true">↗</span>
      </button>
    </div>
    {openFailed && <small role="alert">{ru ? "Нажмите Win + N для открытия уведомлений" : "Press Win + N to open notifications"}</small>}
    {unavailable && <small role="status">{ru ? "Показатели системы недоступны" : "System metrics are unavailable"}</small>}
    <EventList ru={ru} now={now} alerts={alerts} notices={notices} />
  </div>;
}
