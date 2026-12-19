import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";

type Props = { ru: boolean };
const shapes = {
  add: "M5 12h14M12 5v14",
  copy: "M7 8h13v13H7zM4 16H3V3h13v2",
  remove: "m6 6 12 12M6 18 18 6",
  done: "M4 12l5 5L20 6",
  shelf: "M3 9 2 19a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2L21 9M3 15h5a4 4 0 0 0 8 0h5M12 2v10m-4-4 4 4 4-4",
  music: "M9 17V6l11-3v11M9 10l11-3M9 17a3.5 2.8 0 1 1-7 0 3.5 2.8 0 1 1 7 0Zm11-3a3.5 2.8 0 1 1-7 0 3.5 2.8 0 1 1 7 0Z",
  previous: "M12 5v7l10-7v14l-10-7v7L2 12Z",
  next: "M12 5v7L2 5v14l10-7v7l10-7Z",
  play: "M6 3.5 21 12 6 20.5Z",
  pause: "M6 4h3.5v16H6zM15 4h3.5v16H15z",
};

function Glyph({ name }: { name: keyof typeof shapes }) {
  const solid = ["play","pause","previous","next"].includes(name);
  return <svg viewBox="0 0 24 24" fill={solid ? "currentColor" : "none"} stroke="currentColor"
    strokeLinecap="round" strokeLinejoin="round" strokeWidth={solid ? 1.2 : 1.75} aria-hidden="true">
    <path d={shapes[name]} />
  </svg>;
}

const limit = 12;
const validationLimit = 32; // Native nook_validate request limit.
const storageKey = "muelle.nook.shelf.v1";
const shelfEvent = "muelle-shelf-updated";
type Shelf = { paths: string[]; temporary: boolean; issue?: "read" | "invalid" | "partial" };
let current: Shelf | undefined;

// Treat persistence and drag data as untrusted. Rust separately verifies
// volume type and file metadata before staging or acting on a path.
function localPath(input: unknown) {
  if (typeof input !== "string" || input.length > 4096) return null;
  const path = input.replaceAll("/", "\\");
  if (!/^[a-z]:\\/i.test(path)) return null;
  const parts = path.slice(3).split("\\");
  if (parts.some(part => !part || /[<>:"|?*\x00-\x1f\u202a-\u202e\u2066-\u2069]|[. ]$/u.test(part)
    || /^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(part))) return null;
  return path;
}

function unique(values: unknown, maximum = limit): string[] {
  if (!Array.isArray(values)) return [];
  const paths = new Map<string,string>();
  for (const raw of values.slice(0,128)) {
    const path = localPath(raw);
    if (path && !paths.has(path.toLowerCase())) paths.set(path.toLowerCase(),path);
    if (paths.size >= maximum) break;
  }
  return [...paths.values()];
}

function shelf(): Shelf {
  if (current) return current;
  try {
    const raw = window.localStorage.getItem(storageKey);
    current = { paths: raw && raw.length < 110000 ? unique(JSON.parse(raw)) : [], temporary: false };
  } catch {
    current = { paths: [], temporary: false, issue: "read" };
  }
  return current;
}

function publish(next: Shelf) {
  current = next;
  window.dispatchEvent(new Event(shelfEvent));
}

function save(paths: string[], issue?: Shelf["issue"]) {
  try {
    window.localStorage.setItem(storageKey,JSON.stringify(paths));
    publish({paths, temporary:false, issue});
  } catch {
    publish({paths, temporary:true, issue});
  }
}

// Center owns the one Tauri drop subscription, including while another tab
// is open. Persist before notifying a mounted shelf to avoid losing late drops.
export async function addNookFiles(input: string[]): Promise<boolean> {
  // Directories and missing files must not occupy the first twelve slots.
  const paths = unique(input,validationLimit);
  try {
    if (paths.length) {
      const accepted = unique(await invoke<string[]>("nook_validate",{paths}));
      if (accepted.length) {
        save(unique([...accepted,...shelf().paths]),accepted.length < input.length ? "partial" : undefined);
        return true;
      }
    }
  } catch {
    publish({...shelf(),issue:"read"});
    return false;
  }
  publish({...shelf(),issue:"invalid"});
  return false;
}

function FileMark({name}:{name:string}) {
  const ext = name.includes(".") ? name.split(".").at(-1)?.slice(0,4).toUpperCase() : "";
  const tint = /^(PNG|JPG|JPEG|WEBP|GIF)$/.test(ext ?? "") ? "violet"
    : /^(XLSX|XLS|CSV)$/.test(ext ?? "") ? "green"
    : /^(PDF|PPT|PPTX)$/.test(ext ?? "") ? "red" : "blue";
  return <span className={"nm-file-mark nm-"+tint} aria-hidden="true">{ext || "•"}</span>;
}

function shelfStatus(data:Shelf,ru:boolean) {
  if (data.issue==="read") return ru?"Не удалось прочитать данные":"Could not read the file list";
  if (data.issue==="partial") return ru?"Часть файлов пропущена":"Some files were skipped";
  if (data.issue) return ru?"Выберите локальный файл":"Choose a local file";
  if (data.temporary) return ru?"Только на время сеанса":"This session only";
  return ru?"Здесь хранятся только ссылки":"Only references are stored";
}

export function NookFiles({ru}:Props) {
  const [data,setData] = useState(shelf);
  const [task,setTask] = useState<"pick"|"copy"|"reveal"|null>(null);
  const [error,setError] = useState(false);
  const [copied,setCopied] = useState("");
  const timer = useRef<number | undefined>(undefined);
  const live = useRef(false);

  useEffect(()=>{
    live.current=true;
    const sync=()=>{setData(shelf());setError(false);};
    sync();
    window.addEventListener(shelfEvent,sync);
    return ()=>{
      live.current=false;
      window.removeEventListener(shelfEvent,sync);
      window.clearTimeout(timer.current);
    };
  },[]);

  async function act(action:"pick"|"copy"|"reveal",path="") {
    if(task) return;
    setTask(action);
    setError(false);
    setCopied("");
    window.clearTimeout(timer.current);
    try {
      if(action==="pick") {
        const paths=await invoke<string[]>("nook_pick");
        if(paths.length) await addNookFiles(paths);
      } else {
        await invoke(action==="copy"?"nook_copy":"nook_reveal",{path});
        if(action==="copy" && live.current) {
          setCopied(path);
          timer.current=window.setTimeout(()=>setCopied(""),1600);
        }
      }
    } catch { if(live.current) setError(true); }
    finally { if(live.current) setTask(null); }
  }

  const add=ru?"Добавить файлы":"Add files";
  const issue=error ? (ru?"Не удалось выполнить действие":"Could not complete the action") : shelfStatus(data,ru);
  const status=copied ? (ru?"Файл скопирован":"File copied") : issue;
  return <section className="nm-files" data-picking={task==="pick"} aria-label={ru?"Полка файлов":"File shelf"}>
    {!data.paths.length ? <button className="nm-drop" type="button" onClick={()=>act("pick")}
      aria-label={add} disabled={!!task}>
      <Glyph name="shelf"/>
      <b>{ru?"Перетащите файлы сюда":"Drop files here"}</b>
      <span>{add}…</span>
    </button> :
      <ul className="nm-list">
        {data.paths.map(path=>{
          const parts=path.split("\\");
          const name=parts.at(-1) ?? "";
          const reveal=(ru?"Показать в Проводнике":"Show in Explorer")+" — "+name;
          const copy=(ru?"Скопировать файл":"Copy file")+" — "+name;
          const remove=(ru?"Убрать с полки":"Remove from shelf")+" — "+name;
          return <li key={path}>
            <button type="button" className="nm-reveal" title={path} aria-label={reveal}
              disabled={!!task} onClick={()=>act("reveal",path)}>
              <FileMark name={name}/>
              <span><b dir="auto">{name}</b><small dir="auto">{parts.at(-2)}</small></span>
            </button>
            <button type="button" className="nm-action" title={copy} aria-label={copy}
              disabled={!!task} onClick={()=>act("copy",path)}>
              <Glyph name={copied===path?"done":"copy"}/>
            </button>
            <button type="button" className="nm-action" title={remove} aria-label={remove}
              disabled={!!task} onClick={()=>save(shelf().paths.filter(p=>p!==path))}>
              <Glyph name="remove"/>
            </button>
          </li>;
        })}
      </ul>}
    <div className="nm-footer">
      <span>{data.paths.length} / {limit}</span>
      <span role={error || data.issue?"alert":"status"}>{status}</span>
      {!!data.paths.length && <button type="button" aria-label={add} disabled={!!task}
        onClick={()=>act("pick")}><Glyph name="add"/>{add}</button>}
    </div>
  </section>;
}

type Song = { title:string; artist:string; playing:boolean; cover:string|null };
type Transport = "read"|"play-pause"|"previous"|"next";

function artwork(cover:string|null) {
  if (!cover || cover.length>4_000_000) return null;
  return /^data:image\/(?:jpeg|png|webp);base64,[A-Za-z0-9+/]+={0,2}$/i.test(cover)?cover:null;
}

export function NookMedia({ru}:Props) {
  const [track,setTrack]=useState<Song|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState(false);
  const [broken,setBroken]=useState("");
  const sequence=useRef(0);
  const active=useRef<Transport|null>(null);

  async function send(action:Transport) {
    if(active.current && (action==="read" || active.current!=="read")) return;
    const id=++sequence.current;
    active.current=action;
    setPending(action!=="read");
    try {
      const data=await invoke<Song|null>("nook_media",{action});
      if(id===sequence.current) {
        setTrack(data);
        setError(false);
      }
    } catch {
      if(id===sequence.current) setError(true);
    } finally {
      if(id===sequence.current) {active.current=null;setPending(false);}
    }
  }

  useEffect(()=>{
    void send("read");
    const id=window.setInterval(()=>void send("read"),2500);
    return ()=>{++sequence.current;active.current=null;window.clearInterval(id);};
  },[]);

  const cover=artwork(track?.cover ?? null);
  const controls: [Transport,keyof typeof shapes,string][]=[
    ["previous","previous",ru?"Предыдущий трек":"Previous track"],
    ["play-pause",track?.playing?"pause":"play",track?.playing?(ru?"Пауза":"Pause"):(ru?"Воспроизвести":"Play")],
    ["next","next",ru?"Следующий трек":"Next track"],
  ];
  const status=track?.playing?(ru?"Сейчас играет":"Now playing"):(ru?"На паузе":"Paused");
  return <section className="nm-media" aria-label={ru?"Медиаплеер":"Media player"}>
    {track ? <>
      <div className="nm-cover">
        {cover && cover!==broken ? <img src={cover} draggable={false} alt="" onError={()=>setBroken(cover)}/> :
          <Glyph name="music"/>}
      </div>
      <div className="nm-track">
        <small>{track.playing && <span className="nm-bars" aria-hidden="true"><i/><i/><i/><i/></span>}{status}</small>
        <b dir="auto">{track.title || (ru?"Без названия":"Untitled")}</b>
        <span dir="auto">{track.artist}</span>
        <div className="nm-controls">
          {controls.map(([action,icon,label])=><button type="button" key={action} aria-label={label}
            title={label} disabled={pending} onClick={()=>send(action)}><Glyph name={icon}/></button>)}
        </div>
      </div>
    </> : <div className="nm-silent">
      <Glyph name="music"/>
      <b>{ru?"Пока ничего не играет":"Nothing playing"}</b>
      <span>{ru?"Запустите музыку или видео на компьютере":"Play music or a video on your PC"}</span>
    </div>}
    {error && <span role="alert">{ru?"Плеер не ответил":"Player unavailable"}</span>}
  </section>;
}
