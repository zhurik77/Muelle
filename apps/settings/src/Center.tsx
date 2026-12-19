import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Nook } from "./Nook";
import { CREDIT, PRODUCT } from "./brand";
import { addNookFiles } from "./NookModules";
import { useEffect, useRef, useState } from "react";
import { loadConfig, logError } from "./config";
import { resolveLanguage } from "./i18n";
import { NotificationCenter } from "./NotificationCenter";
import { Spaces } from "./Spaces";
import { PluginCatalog } from "./PluginCatalog";

const pages = ["control","notifications","windows","spaces","plugins"] as const;
type Page = typeof pages[number];
export function isNook(target: unknown): target is "nook" | "nook-files" | "nook-media" {
  return target === "nook" || target === "nook-files" || target === "nook-media";
}
export function isPage(v: unknown): v is Page {
  return typeof v === "string" && pages.some(p => p === v);
}

const icons = {
  control: "M5 5h14a3 3 0 0 1 0 6H5a3 3 0 1 1 0-6Zm0 10h14a3 3 0 0 1 0 6H5a3 3 0 0 1 0-6ZM7 8h.1m9.9 10h.1",
  notifications:"M5 10a7 7 0 0 1 14 0v3l2 4H3l2-4zM10 20q2 2 4 0M12 2v1",
  windows:"M7 8h14v12H7zM3 16V4h14M7 12h14",
  spaces:"M3 4h18v16H3zM11 4v16m0-8h10",
  plugins:"M4 4h6a2.5 2.5 0 1 1 5 0h5v6a2.5 2.5 0 1 0 0 5v5h-5a2.5 2.5 0 1 0-5 0H4v-5a2.5 2.5 0 1 0 0-5z",
  close:"m6 6 12 12M6 18 18 6",
  settings:"M12 3v2m0 14v2M3 12h2m14 0h2M5.5 5.5 7 7m10 10 1.5 1.5m-13 0L7 17M17 7l1.5-1.5M19 12a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-4 0a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z",
  network:"M2 8q10-9 20 0M5 12q7-6.5 14 0m-11 4q4-4 8 0m-4 3v.4",
  bluetooth:"m5 7 13 10-6 5V2l6 5L5 17",
  focus:"M20 14A9 9 0 0 1 10 4 9 9 0 1 0 20 14Z",
  display:"M3 4h18v13H3zM8 21h8m-4-4v4",
  quick:"M4 6h4m4 0h8M4 12h8m4 0h4M4 18h4m4 0h8M10 4v4m4 2v4m-4 2v4",
  power:"M13 2 5 14h6l-1 8 9-13h-7z",
  sound:"M3 9h4l5-5v16l-5-5H3zM16 8q3 4 0 8m3-11q6 7 0 14",
  muted:"M3 9h4l5-5v16l-5-5H3zM16 9l6 6m-6 0 6-6",
};
function Icon({name}:{name:keyof typeof icons}) {
  return <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.85"
    strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={icons[name]} /></svg>;
}

type Snapshot = {
  cpu:number|null; ram:number|null; network:string; battery:number|null;
  up:string; down:string; plugins:string[];
};
type Audio = {percent:number; muted:boolean};
export const level = (n?:number|null) =>
  n != null && Number.isInteger(n) && n >= 0 && n <= 100 ? n + "%" : "—";

export function networkName(id:string|undefined, ru:boolean) {
  switch(id) {
    case "offline": return ru ? "Нет сети" : "Offline";
    case "airplane": return ru ? "Авиарежим" : "Airplane mode";
    case "local": return ru ? "Локальная" : "Local only";
    case "Wi-Fi": case "Ethernet": return id;
    default: return "—";
  }
}

type SystemAction = "network" | "bluetooth" | "power" | "focus" | "display" | "quick";
type Props = {ru:boolean; close:()=>void};
type TileProps = {ru:boolean; snapshot:Snapshot|null; act:(id:SystemAction)=>void};
export function ControlTiles({ru,snapshot:s,act}:TileProps) {
  const tiles: [SystemAction,string,string?][] = [
    ["network",ru?"Сеть":"Network",networkName(s?.network,ru)],
    ["bluetooth","Bluetooth"],
    ["focus",ru?"Фокусирование":"Focus"],
    ["display",ru?"Дисплей":"Display"],
    ["power",ru?"Питание":"Power",s?.battery == null ? undefined : level(s.battery)],
    ["quick",ru?"Панель Windows":"Quick settings"],
  ];
  return <>
    <div className="cc-tiles">{tiles.map(([id,text,note])=>
      <button key={id} type="button" onClick={()=>act(id)} data-action={id}>
        <i><Icon name={id} /></i>
        <span>{text}{note && <small>{note}</small>}</span>
      </button>)}</div>
    <div className="cc-readings">
      <div className="cc-gauges">
        {([[ru?"ЦП":"CPU",s?.cpu],[ru?"Память":"Memory",s?.ram]] as const).map(([label,n])=>
          <div key={label}><div>{label}<b>{level(n)}</b></div>
            <meter min={0} max={100} value={n ?? 0} aria-label={label}/></div>)}
      </div>
      <div className="cc-network"><span>{ru?"Загрузка":"Download"} <b>↓ {s?.down ?? "—"}</b></span>
        <span>{ru?"Отдача":"Upload"} <b>↑ {s?.up ?? "—"}</b></span></div>
      {!!s?.plugins.length && <div className="cc-plugins">{s.plugins.map((p,i)=>
        <span key={i} dir="auto" title={p}>{p}</span>)}</div>}
    </div>
  </>;
}

function Control({ru,close}:Props) {
  const [snapshot,sample]=useState<Snapshot|null>(null);
  const [audio,setAudio]=useState<Audio|null>(null);
  const [volume,setVolume]=useState<number|null>(null);
  const [error,setError]=useState(false);
  const audioSeq=useRef(0);
  const change=async(percent:number|null,toggle:boolean)=>{
    const seq=++audioSeq.current;
    try {
      const current=await invoke<Audio>("center_audio",{percent,toggle});
      if (seq===audioSeq.current) {
        setAudio(current);
        if (percent!=null || toggle) setVolume(null);
      }
    } catch {
      if(seq===audioSeq.current) { setAudio(null); setVolume(null); }
    }
  };
  useEffect(()=>{
    let live=true;
    let timer:number;
    async function tick(){
      void change(null,false);
      try {
        const data=await invoke<Snapshot>("center_snapshot");
        if(live) sample(data);
      } catch { if(live) sample(null); }
      if(live) timer=window.setTimeout(tick,2000);
    }
    void tick();
    return ()=>{live=false; ++audioSeq.current; window.clearTimeout(timer);};
  },[]);
  const act=(action:SystemAction|"sound")=>invoke("center_action",{action}).then(close).catch(()=>setError(true));
  const sound=ru?"Звук":"Sound";
  return <div className="cc-control">
    <ControlTiles ru={ru} snapshot={snapshot} act={act}/>
    <div className="cc-audio">
      <div><button onClick={()=>act("sound")}>{sound} ›</button><span>{level(volume ?? audio?.percent)}</span></div>
      {audio ? <div>
        <button aria-label={audio.muted ? (ru?"Включить звук":"Unmute") : (ru?"Выключить звук":"Mute")}
          onClick={()=>change(null,true)}><Icon name={audio.muted?"muted":"sound"}/></button>
        <input aria-label={sound} type="range" min={0} max={100} value={volume ?? audio.percent}
          onChange={e=>setVolume(e.currentTarget.valueAsNumber)}
          onPointerUp={e=>{if(volume!=null) void change(e.currentTarget.valueAsNumber,false);}}
          onKeyUp={e=>{if(volume!=null) void change(e.currentTarget.valueAsNumber,false);}}
          onPointerCancel={()=>setVolume(null)} />
      </div> : <small>{ru?"Выбрать устройство вывода":"Select an output device"}</small>}
    </div>
    {error && <span role="alert">{ru?"Не удалось открыть настройки Windows":"Could not open Windows settings"}</span>}
  </div>;
}

function close(){void getCurrentWindow().close().catch(logError("close center"));}
export function Center() {
  const [page,setPage]=useState<Page|null>(null);
  const [nook,setNook]=useState(false);
  const [filesRequest,requestFiles]=useState(0);
  const [musicRequest,requestMusic]=useState(0);
  const [dragging,setDragging]=useState(false);
  const [revision,refresh]=useState(0);
  const [ru,setRu]=useState(false);
  const [failed,setFailed]=useState(false);
  useEffect(()=>{
    let live=true, received=false;
    const show=(target: string)=>{
      setFailed(false);
      setNook(isNook(target));
      setPage(isPage(target)?target:null);
      requestFiles(n=>target==="nook-files"?n+1:0);
      requestMusic(n=>target==="nook-media"?n+1:0);
      setDragging(false);
      refresh(n=>n+1);
    };
    const subscription=listen<string>("center-page",({payload})=>{
      if(live && (isPage(payload)||isNook(payload))){received=true;show(payload);}
    });
    Promise.all([loadConfig(),subscription.then(()=>invoke<string>("center_page"))]).then(([config,initial])=>{
      if(!live) return;
      const language=resolveLanguage(config.language,navigator.language);
      setRu(language==="ru");
      document.documentElement.lang=language==="ru"?"ru":"en";
      if(!received) show(isPage(initial)||isNook(initial)?initial:"control");
    }).catch(()=>{if(live)setFailed(true);});
    const key=(e:KeyboardEvent)=>{if(e.key==="Escape" && !e.defaultPrevented) close();};
    let timer:number;
    const blur=()=>{
      window.clearTimeout(timer);
      timer=window.setTimeout(()=>{
        if(!document.hasFocus() && !document.querySelector(".sp-new, .nm-files[data-picking='true']")) close();
      },180);
    };
    window.addEventListener("blur",blur);
    window.addEventListener("keydown",key);
    return ()=>{
      live=false;
      window.clearTimeout(timer);
      window.removeEventListener("blur",blur);
      window.removeEventListener("keydown",key);
      void subscription.then(stop=>stop()).catch(logError("center listener"));
    };
  },[]);
  useEffect(()=>{
    if(!nook) return;
    let live=true;
    const subscription=getCurrentWebview().onDragDropEvent(({payload})=>{
      if(!live) return;
      setDragging(payload.type==="enter" || payload.type==="over");
      if(payload.type!=="drop") return;
      requestFiles(n=>n+1);
      requestMusic(0);
      setFailed(false);
      void addNookFiles(payload.paths).catch(()=>{if(live)setFailed(true);});
    });
    void subscription.catch(()=>{if(live)setFailed(true);});
    return ()=>{
      live=false;
      void subscription.then(stop=>stop()).catch(logError("notch listener"));
    };
  },[nook]);
  if(nook) return <>
    <Nook ru={ru} close={close} filesRequest={filesRequest} musicRequest={musicRequest}
      go={page=>invoke("open_center",{page}).catch(()=>setFailed(true))}/>
    {dragging && <div className="nook-drop">{ru?"Добавить на полку":"Add to shelf"}</div>}
    {failed && <button className="nook-error" onClick={()=>setFailed(false)}>
      {ru?"Не удалось выполнить действие · Закрыть":"Action unavailable · Dismiss"}</button>}
  </>;
  const names=ru?["Пункт управления","Центр уведомлений","Окна","Пространства","Плагины"]
    :["Control Center","Notification Center","Windows","Spaces","Plugins"];
  const settings=ru?"Настройки "+PRODUCT:PRODUCT+" Settings";
  return <main className="cc-panel">
    <header data-tauri-drag-region="">
      <div className="cc-heading" data-tauri-drag-region="">
        <h1 data-tauri-drag-region="">{page?names[pages.indexOf(page)]:PRODUCT}</h1>
        <small data-tauri-drag-region="">{PRODUCT} · {CREDIT}</small>
      </div>
      <button title={settings} aria-label={settings}
        onClick={()=>invoke("open_center",{page:"settings"}).catch(()=>setFailed(true))}><Icon name="settings"/></button>
      <button aria-label={ru?"Закрыть":"Close"} onClick={close}><Icon name="close"/></button>
    </header>
    <nav>{pages.map((p,i)=>
      <button type="button" key={p} data-panel={p} title={names[i]} aria-label={names[i]}
        aria-pressed={p===page} onClick={()=>setPage(p)}><Icon name={p}/></button>)}</nav>
    {failed && <p role="alert">{ru?"Не удалось открыть панель":"Panel unavailable"}</p>}
    <section key={String(page)+revision} className="cc-body">
      {page==="control" && <Control ru={ru} close={close} />}
      {page==="notifications" && <NotificationCenter ru={ru} close={close} />}
      {(page==="windows" || page==="spaces") && <Spaces mode={page} ru={ru} close={close} />}
      {page==="plugins" && <PluginCatalog ru={ru}/>}
    </section>
  </main>;
}
