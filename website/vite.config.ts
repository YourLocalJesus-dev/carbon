import { basename } from 'node:path'
import { createElement, type ComponentType } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { defineConfig } from 'vite'
import Layout from './src/Layout'
import Home from './src/Home'
import Download from './src/Download'
import Privacy from './src/Privacy'
import Terms from './src/Terms'

const pages: Record<string, ComponentType> = {
  'index.html': Home,
  'download.html': Download,
  'privacy.html': Privacy,
  'terms.html': Terms,
}

export default defineConfig({
  base: './',
  build: { rollupOptions: { input: Object.keys(pages) } },
  plugins: [{
    name: 'carbon-static-pages',
    transformIndexHtml(html, context) {
      const page = pages[basename(context.filename)]
      if (!page) return html
      const content = renderToStaticMarkup(createElement(Layout, { children: createElement(page) }))
      return html.replace('<!--page-->', () => content)
    },
  }],
})
