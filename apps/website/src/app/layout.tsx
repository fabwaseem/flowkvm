import type { Metadata, Viewport } from "next";
import { Urbanist } from "next/font/google";
import "./globals.css";

const urbanist = Urbanist({ variable: "--font-urbanist", subsets: ["latin"], display: "swap" });

const description =
  "One keyboard and mouse for all your PCs and Macs. Move the pointer off the edge of the screen and keep working on the next computer. Free, open source and encrypted, for Windows, macOS and Linux.";

export const metadata: Metadata = {
  title: "FlowKVM: one keyboard and mouse for every computer",
  description,
  applicationName: "FlowKVM",
  keywords: ["software KVM", "share keyboard and mouse", "Synergy alternative", "Barrier", "Input Leap", "Mouse without Borders", "Windows", "macOS", "Linux"],
  openGraph: { title: "FlowKVM", description, type: "website", siteName: "FlowKVM" },
  twitter: { card: "summary_large_image", title: "FlowKVM", description },
};

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: dark)", color: "#121212" },
    { media: "(prefers-color-scheme: light)", color: "#f3f3f1" },
  ],
};

// Applies the theme the visitor picked before the first paint, so the page never flashes.
const themeScript = `try{var t=localStorage.getItem("theme");if(t==="light"||t==="dark")document.documentElement.dataset.theme=t}catch(e){}`;

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en" className={`${urbanist.variable} antialiased`} suppressHydrationWarning>
      <head>
        <script dangerouslySetInnerHTML={{ __html: themeScript }} />
      </head>
      <body className="min-h-screen overflow-x-hidden">{children}</body>
    </html>
  );
}
