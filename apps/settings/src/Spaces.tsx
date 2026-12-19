import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";

type Props = { mode: "windows" | "spaces"; ru: boolean; close: () => void };
type AppWindow = { key: string; app: string; title: string; icon: string | null; minimized: boolean };
type Layout = { name: string; count: number };
type Report = { restored: number; total: number };

const failures: Record<string, [string, string]> = {
  mission: ["Не удалось открыть Mission Control. Попробуйте «Представление задач».", "Could not open Mission Control. Try Task View."],
  name: ["Введите название до 40 символов", "Use a name up to 40 characters long"],
  duplicate: ["Это название уже занято", "That name is already in use"],
  empty: ["Выберите хотя бы одно окно", "Choose at least one window"],
  selection: ["Выберите до 128 окон", "Choose up to 128 windows"],
  limit: ["Сохранено 16 раскладок. Удалите лишнюю", "All 16 slots are full. Remove one layout"],
  storage: ["Проверьте файл spaces.json в папке Muelle", "Check spaces.json in your Muelle folder"],
  stale: ["Список окон изменился. Обновите его", "Windows have changed. Refresh the list"],
  missing: ["Раскладка удалена. Обновите список", "Layout removed. Refresh the list"],
};

function Mark({ glyph }: { glyph: "refresh" | "view" | "search" | "delete" | "layout" | "mission" }) {
  const paths = {
    mission: "M2 3h7v5H2zm10 0h6v9h-6zM2 11h7v6H2zm10 4h6v2h-6z",
    refresh: "M16.5 9a7 7 0 1 0 .1 4M16.5 4v5h-5",
    view: "M4 4h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM7 4v12M11 8h4m-4 4h2",
    search: "M14 8.5a5.5 5.5 0 1 1-11 0 5.5 5.5 0 0 1 11 0Zm-1.6 3.9L17 17",
    delete: "M3 5h14m-9-.5V3h4v1.5M5 5l.8 11a1 1 0 0 0 1 1h6.4a1 1 0 0 0 1-1L15 5M8.5 8v6m3-6v6",
    layout: "M4 4h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM11 4v12m0-6h7",
  };
  return <svg width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor"
    strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d={paths[glyph]} />
  </svg>;
}

function Caption({ item, ru }: { item: AppWindow; ru: boolean }) {
  return <>
    {item.icon ? <img alt="" width="31" height="31" src={item.icon} draggable={false} />
      : <span className="sp-monogram" aria-hidden="true">{Array.from(item.app)[0]?.toUpperCase()}</span>}
    <span className="sp-caption">
      <b dir="auto">{item.title || item.app}</b>
      <small dir="auto">{item.app}{item.minimized && (ru ? " · Свёрнуто" : " · Minimized")}</small>
    </span>
  </>;
}

export function Spaces(props: Props) {
  return <SpacePanel key={props.mode} {...props} />;
}

function SpacePanel({ mode, ru, close }: Props) {
  const switching = mode === "windows";
  const [windows, setWindows] = useState<AppWindow[]>([]);
  const [layouts, setLayouts] = useState<Layout[]>([]);
  const [selected, setSelected] = useState<string[]>([]);
  const [confirm, setConfirm] = useState("");
  const [index, setIndex] = useState(0);
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [refresh, setRefresh] = useState(0);
  const active = useRef<HTMLButtonElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const details = useRef<HTMLDetailsElement>(null);

  useEffect(() => {
    let current = true;
    setBusy(true);
    setError("");
    setMessage("");
    setConfirm("");
    const saved = switching ? Promise.resolve([]) : invoke<Layout[]>("list_spaces");
    void Promise.all([invoke<AppWindow[]>("list_windows"), saved]).then(([live, layouts]) => {
      if (!current) return;
      setWindows(live);
      setLayouts(layouts);
      setSelected(live.filter(item => !item.minimized).map(item => item.key));
      setIndex(0);
    }).catch(reason => {
      if (current) setError(String(reason));
    }).finally(() => {
      if (current) {
        setBusy(false);
        field.current?.focus();
      }
    });
    return () => { current = false; };
  }, [switching, refresh]);

  const query = value.trim().toLocaleLowerCase();
  const matches = switching ? windows.filter(item =>
    (item.app + " " + item.title).toLocaleLowerCase().includes(query)) : [];
  const visible = windows.filter(item => !item.minimized);
  const choice = matches[index];
  useEffect(() => {
    active.current?.scrollIntoView({ block: "nearest" });
  }, [choice]);

  async function run(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setError("");
    setMessage("");
    setConfirm("");
    try { await action(); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }

  function activate(key: string) {
    void run(async () => {
      await invoke("switch_window", { key });
      close();
    });
  }

  function navigate(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing || busy || !matches.length) return;
    if (event.key === "Enter" && choice) {
      event.preventDefault();
      activate(choice.key);
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      const direction = event.key === "ArrowDown" ? 1 : -1;
      setIndex(current => (current + direction + matches.length) % matches.length);
    }
  }

  function save() {
    void run(async () => {
      const name = value.trim();
      setLayouts(await invoke<Layout[]>("save_space", { name, keys: selected }));
      setValue("");
      setMessage(ru ? "Раскладка сохранена" : "Layout saved");
      if (details.current) details.current.open = false;
    });
  }

  function restore(name: string) {
    void run(async () => {
      const { restored, total } = await invoke<Report>("restore_space", { name });
      setMessage(ru ? `Восстановлено окон ${restored} из ${total}` : `Restored ${restored} of ${total} windows`);
    });
  }

  function remove(name: string) {
    if (confirm !== name) {
      setConfirm(name);
      return;
    }
    void run(async () => {
      setLayouts(await invoke<Layout[]>("remove_space", { name }));
      setMessage(ru ? "Раскладка удалена" : "Layout deleted");
    });
  }

  const search = ru ? "Поиск по окнам и приложениям" : "Search windows and apps";
  const label = ru ? "Название раскладки" : "Layout name";
  const view = ru ? "Представление задач" : "Task View";
  const reload = ru ? "Обновить список" : "Refresh list";
  const all = visible.map(w => w.key);
  const feedback = error
    ? failures[error]?.[ru ? 0 : 1] ?? (ru ? "Не удалось выполнить действие" : "Could not complete the action")
    : message;
  return <section className="sp-panel" aria-busy={busy}>
    {switching ? <>
      <div className="sp-search">
        <Mark glyph="search" />
        <input ref={field} type="search" autoFocus role="combobox" aria-controls="sp-options"
          aria-activedescendant={choice ? "sp-option-" + index : undefined} aria-expanded={true}
          aria-label={search} placeholder={search} value={value}
          onChange={event => { setValue(event.target.value); setIndex(0); }}
          onKeyDown={navigate} />
      </div>
      <div id="sp-options" role="listbox" className="sp-scroll" aria-label={ru ? "Окна" : "Windows"}>
        {matches.map((item, i) => <button type="button" className="sp-window" key={item.key}
          role="option" aria-selected={index === i} id={"sp-option-" + i} tabIndex={-1}
          ref={i === index ? active : undefined} disabled={busy} title={item.title || item.app}
          onClick={() => activate(item.key)}>
          <Caption item={item} ru={ru} />
          {index === i && <span className="sp-return" aria-hidden="true">↵</span>}
        </button>)}
        {!busy && !error && !matches.length && <div className="sp-empty">
          {ru ? "Окна не найдены" : "No matching windows"}
        </div>}
      </div>
    </> : <>
      <form className="sp-new" onSubmit={event => { event.preventDefault(); save(); }}>
        <div className="sp-entry">
          <input ref={field} autoFocus value={value} maxLength={40} placeholder={label} aria-label={label}
            onChange={event => setValue(event.target.value)} />
          <button type="submit" className="sp-primary" disabled={busy || !value.trim() || !selected.length}>
            {ru ? "Сохранить" : "Save"}
          </button>
        </div>
        <details ref={details}>
          <summary>{ru ? `Выбрано окон ${selected.length} из ${visible.length}`
            : `${selected.length} of ${visible.length} windows selected`}</summary>
          {visible.length > 0 && <button type="button" className="sp-toggle" disabled={busy}
            onClick={() => setSelected(selected.length === visible.length ? [] : all)}>
            {selected.length === visible.length ? (ru ? "Снять выбор" : "Deselect all") : (ru ? "Выбрать все" : "Select all")}
          </button>}
          <div className="sp-pick">
            {visible.map(item => <label key={item.key} className="sp-window" title={item.title || item.app}>
              <input type="checkbox" checked={selected.includes(item.key)} disabled={busy}
                onChange={event => setSelected(event.target.checked ? [...selected, item.key] : selected.filter(k => k !== item.key))} />
              <Caption item={item} ru={ru} />
            </label>)}
          </div>
        </details>
      </form>
      <div className="sp-scroll">
        {layouts.map(({ name, count }) => {
          const deleting = confirm === name;
          const prompt = deleting ? (ru ? "Подтвердить удаление" : "Confirm deletion")
            : (ru ? "Удалить " : "Delete ") + name;
          return <div key={name} className="sp-layout">
            <button type="button" className="sp-restore" title={(ru ? "Восстановить " : "Restore ") + name}
              disabled={busy} onClick={() => restore(name)}>
              <span className="sp-tile"><Mark glyph="layout" /></span>
              <span className="sp-caption">
                <b dir="auto">{name}</b>
                <small>{ru ? `Окон ${count} · Восстановить` : `${count} · Restore layout`}</small>
              </span>
            </button>
            {deleting && <button type="button" className="sp-button" onClick={() => setConfirm("")}>
              {ru ? "Отмена" : "Cancel"}
            </button>}
            <button type="button" className={deleting ? "sp-button sp-danger" : "sp-button"}
              disabled={busy} title={prompt} aria-label={prompt} onClick={() => remove(name)}>
              {deleting ? (ru ? "Удалить" : "Delete") : <Mark glyph="delete" />}
            </button>
          </div>;
        })}
        {!busy && !error && !layouts.length && <div className="sp-empty">
          <Mark glyph="layout" />
          <b>{ru ? "Сохраните расположение окон" : "Save your window positions"}</b>
          {ru ? "При восстановлении переместятся только ещё открытые окна."
            : "Restoring only moves windows that are still open."}
        </div>}
      </div>
    </>}
    <div role="status" className="sp-status">
      {busy ? (ru ? "Подождите…" : "Please wait…") : feedback || (switching
        ? (ru ? "↑ ↓ Выбор окна    ↵ Переключиться" : "↑ ↓ Select    ↵ Switch")
        : (ru ? "Раскладки действуют для открытых окон" : "Layouts apply to open windows"))}
    </div>
    <div className="sp-toolbar">
      <button className="sp-button sp-primary" type="button" title="Mission Control" disabled={busy}
        onClick={() => void run(async () => { await invoke("open_mission_control"); close(); })}>
        <Mark glyph="mission" />Mission Control
      </button>
      <button className="sp-button" type="button" title={view} disabled={busy} onClick={() => {
        void run(async () => { await invoke("center_action", { action: "task-view" }); close(); });
      }}><Mark glyph="view" />{view}</button>
      <button className="sp-button" type="button" title={reload} aria-label={reload}
        disabled={busy} onClick={() => setRefresh(refresh + 1)}><Mark glyph="refresh" /></button>
    </div>
  </section>;
}
