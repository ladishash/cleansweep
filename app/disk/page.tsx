import { CleanSweep } from "@/components/clean-sweep"

/** The disk map in a window of its own, opened by `open_disk` in Rust. */
export default function Page() {
  return (
    <div className="h-svh">
      <CleanSweep disk />
    </div>
  )
}
