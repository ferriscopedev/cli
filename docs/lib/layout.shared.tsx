import type { BaseLayoutProps } from 'fumadocs-ui/layouts/shared';
import { gitConfig } from './shared';

export function baseOptions(): BaseLayoutProps {
  return {
    nav: {
      title: (
        <span className="docs-site-title">
          <img src="/cli/img/ferriscope-icon.png" alt="" />
          Ferriscope CLI Docs
        </span>
      ),
    },
    githubUrl: `https://github.com/${gitConfig.user}/${gitConfig.repo}`,
    themeSwitch: {
      mode: 'light-dark-system',
    },
  };
}
