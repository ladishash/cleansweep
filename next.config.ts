import type { NextConfig } from "next"

// Tauri serves plain files, so the app is exported as a static site.
const nextConfig: NextConfig = {
  output: "export",
  images: { unoptimized: true },
  devIndicators: false,
}

export default nextConfig
