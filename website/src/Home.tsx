export default function Home() {
  return (
    <>
      <img className="mark" src="carbon.png" alt=""/>
      <h1>Carbon Browser</h1>
      <p className="lead">A desktop browser for Windows, built in Rust.</p>
      <p>Carbon opens websites with Microsoft WebView2. To try the same page in Servo, press <kbd>Ctrl + Shift + E</kbd>. Your tabs and bookmarks stay in the same window.</p>
      <a className="button" href="download.html">Download Carbon <span>→</span></a>
    </>
  )
}
