export default function Privacy() {
  return (
    <>
      <h1>Privacy Policy</h1>
      <p>This policy covers this download site and the Carbon Native Windows preview.</p>
      <h2>Website and downloads</h2>
      <p>These pages use no analytics scripts, advertising trackers or cookies. The hosting provider receives your IP address, requested file, browser information and request time and may retain server logs. Following an external link sends a request to that provider.</p>
      <h2>Data on your computer</h2>
      <p>Carbon saves settings, bookmarks, browsing history and session information in <code>%LOCALAPPDATA%\Carbon Native</code>. Websites can store cookies and other data. WebView2 keeps its own storage in the <code>WebView2</code> subfolder, separate from Servo.</p>
      <h2>Network requests</h2>
      <p>Sites you visit receive your IP address and information sent by the browser. Searches go to your selected search engine. Online suggestions, when enabled, may send text as you type. Filter list refreshes contact the list providers. Carbon’s Servo filters do not apply to WebView2 pages.</p>
      <p>Microsoft’s runtime may send diagnostic information under its own settings. Read <a href="https://privacy.microsoft.com/privacystatement">Microsoft’s privacy statement</a> for details.</p>
      <h2>Private windows</h2>
      <p>Private windows use a separate session. Close all private windows to end it. Downloads remain on disk. Private browsing does not hide traffic from websites or network operators.</p>
      <h2>Removing data</h2>
      <p>Uninstalling leaves your profile in place. Clearing Servo data does not clear WebView2. To reset WebView2, close Carbon and remove only its WebView2 subfolder. To erase the entire profile, first back up any bookmarks you want to keep, then delete the Carbon Native profile folder. Downloaded files must be removed separately.</p>
      <p>For general questions, use <a href="https://github.com/YourLocalJesus-dev/carbon/issues">GitHub Issues</a>. Do not post private information there.</p>
    </>
  )
}
