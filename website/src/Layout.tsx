import type { ReactNode } from 'react'

export default function Layout({ children }: { children: ReactNode }) {
  return (
    <>
      <header><a className="brand" href="index.html"><img src="carbon.png" alt=""/>Carbon</a>
<nav><a href="download.html">Downloads</a><a href="https://github.com/YourLocalJesus-dev/carbon">GitHub ↗</a></nav></header>
      <main>{children}</main>
      <footer><a href="terms.html">Terms &amp; Conditions</a><a href="privacy.html">Privacy Policy</a><a href="Apache-2.0.txt">Apache 2.0</a></footer>
    </>
  )
}
