import { CleanSweep } from "@/components/clean-sweep"

/** The disk map's own window, opened by `open_disk` in Rust. */
export default function Page() {
  return <CleanSweep disk />
}
