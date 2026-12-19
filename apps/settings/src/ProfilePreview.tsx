import coast from "./assets/wallpapers/desktop-04.jpg";
import hills from "./assets/wallpapers/desktop-11.jpg";
import files from "./assets/icons/file-explorer.webp";
import downloads from "./assets/icons/downloads.webp";
import trash from "./assets/icons/recycle-bin.webp";

/** Static illustrations. No sampling or window capture from Settings. */
export function ProfilePreview({ work = false }: { work?: boolean }) {
  return (
    <span className="preview-screen desktop-profile" data-work={work} dir="ltr">
      <img className="preview-wallpaper" alt="" src={work ? hills : coast} />
      <span className="profile-bar">
        <b>DockTempo</b>
        {work && <span>CPU · RAM ↑↓</span>}
        <svg width="12" height="9" viewBox="0 0 16 12" fill="none" stroke="currentColor" strokeWidth="1.8">
          <path d="M1 4Q8 -2 15 4M3.5 6.7Q8 3 12.5 6.7M6 9Q8 7.3 10 9M7.4 11h1.2" />
        </svg>
        9:41
      </span>
      {work && <span className="profile-window"><i /><i /><i /></span>}
      <span className="profile-dock">
        <img alt="" src={files} />
        <i className="profile-browser" />
        <i className="profile-notes" />
        {work && <i className="profile-terminal">›_</i>}
        <span />
        <img alt="" src={downloads} />
        <img alt="" src={trash} />
      </span>
    </span>
  );
}
