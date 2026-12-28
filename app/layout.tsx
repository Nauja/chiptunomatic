import type { Metadata } from 'next';
import {
  GoogleTagManagerBody,
  GoogleTagManagerHead,
} from '@/components/GoogleTagManager';
import { SiteFooter } from '@/components/SiteFooter';
import 'bootstrap/dist/css/bootstrap-grid.min.css';
import 'bootstrap/dist/css/bootstrap-utilities.min.css';
import 'bootstrap-icons/font/bootstrap-icons.css';
import './globals.css';

export const metadata: Metadata = {
  metadataBase: new URL('https://nauja.github.io/chiptunomatic/'),
  title: 'CHIPTUNOMATIC',
  description: 'Convert any file into chiptune music',
  openGraph: {
    title: 'CHIPTUNOMATIC',
    description: 'Convert any file into chiptune music',
    type: 'website',
    siteName: 'CHIPTUNOMATIC',
    url: 'https://nauja.github.io/chiptunomatic/',
    images: [
      {
        url: '/opengraph-image.png',
        width: 1731,
        height: 908,
        alt: 'CHIPTUNOMATIC — file to chiptune converter',
      },
    ],
  },
  twitter: {
    card: 'summary_large_image',
    title: 'CHIPTUNOMATIC',
    description: 'Convert any file into chiptune music',
    images: ['/opengraph-image.png'],
  },
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <head>
        <GoogleTagManagerHead />
      </head>
      <body>
        <GoogleTagManagerBody />
        <div className="site-shell d-flex flex-column min-vh-100">
          <div className="site-content flex-fill d-flex flex-column">{children}</div>
          <SiteFooter />
        </div>
      </body>
    </html>
  );
}
