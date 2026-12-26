import { Inter } from 'next/font/google';
import { Provider } from '@/components/provider';
import './global.css';

const inter = Inter({ subsets: ['latin'] });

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
      <body className="flex min-h-screen flex-col">
        <Provider>{children}</Provider>
      </body>
    </html>
  );
}
