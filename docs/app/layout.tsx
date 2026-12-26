import { Inter } from 'next/font/google';
import { Provider } from '@/components/provider';
import './global.css';

const inter = Inter({ subsets: ['latin'] });

const domainRedirect = `
  if (window.location.hostname === 'ferriscopedev.github.io') {
    window.location.replace(
      'https://ferriscope.dev' +
        window.location.pathname +
        window.location.search +
        window.location.hash,
    );
  }
`;

export const metadata = {
  title: {
    template: '%s | Ferriscope CLI Docs',
    default: 'Ferriscope CLI Docs',
  },
  description: 'Ferriscope CLI installation, scans, CI security gates, findings, schedules, and monitoring.',
  icons: { icon: '/cli/favicon.ico' },
};

export default function Layout({ children }: LayoutProps<'/'>) {
  return (
    <html lang="en" className={inter.className} suppressHydrationWarning>
      <head>
        <script dangerouslySetInnerHTML={{ __html: domainRedirect }} />
      </head>
      <body className="flex min-h-screen flex-col">
        <Provider>{children}</Provider>
      </body>
    </html>
  );
}
