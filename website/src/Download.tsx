export default function Download() {
  return (
    <>
      <h1>Downloads</h1>
      <section><h2>Windows</h2>
        <p>Carbon Native · 64-bit preview</p>
        <a className="button" href="Installer.exe" download>Download Installer.exe <span>↓</span></a>
        <a className="hash" href="Installer.exe.sha256" download>SHA-256 checksum</a>
        <p>Close Carbon Native and run the installer. This preview is unsigned, so Windows may show a publisher warning. Avoid sensitive logins.</p>
        <p>Install the <a href="https://developer.microsoft.com/microsoft-edge/webview2/">WebView2 Runtime</a> if it’s missing. Carbon uses Servo when WebView2 is unavailable.</p></section>
      <section className="row"><h2>macOS</h2>In development</section>
      <section className="row"><h2>Linux</h2>In development</section>
    </>
  )
}
