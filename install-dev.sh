#!/bin/bash

# OxMameUI development setup (not needed to just use OxMameUI: see docs/INSTALL.md)
# Detects your Linux distribution and runs the matching install-dev-*.sh script

set -e  # Exit on any error

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

# Function to print colored output
print_status() {
    echo -e "${BLUE}[INFO]${NC} $1"
}

print_success() {
    echo -e "${GREEN}[SUCCESS]${NC} $1"
}

print_warning() {
    echo -e "${YELLOW}[WARNING]${NC} $1"
}

print_error() {
    echo -e "${RED}[ERROR]${NC} $1"
}

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

# Function to detect Linux distribution
detect_distribution() {
    if [ -f /etc/os-release ]; then
        . /etc/os-release
        DISTRO="${ID:-unknown}"
        VERSION="${VERSION_ID:-}"
    elif [ -f /etc/redhat-release ]; then
        DISTRO="rhel"
    elif [ -f /etc/debian_version ]; then
        DISTRO="debian"
    elif [ -f /etc/arch-release ]; then
        DISTRO="arch"
    else
        print_error "Could not detect Linux distribution"
        exit 1
    fi
    
    print_status "Detected distribution: $DISTRO $VERSION"
}

# Function to determine which script to run
get_install_script() {
    case $DISTRO in
        "ubuntu"|"debian"|"linuxmint"|"pop"|"elementary"|"kali"|"parrot")
            echo "install-dev-debian.sh"
            ;;
        "fedora"|"rhel"|"centos"|"rocky"|"almalinux"|"oracle"|"amazon")
            echo "install-dev-rpm.sh"
            ;;
        "arch"|"manjaro"|"endeavouros"|"garuda"|"artix"|"cachyos")
            echo "install-dev-arch.sh"
            ;;
        *)
            print_error "Unsupported distribution: $DISTRO"
            print_status "Supported distributions:"
            echo "  - Debian-based: Ubuntu, Debian, Linux Mint, Pop!_OS, Elementary OS"
            echo "  - RPM-based: Fedora, RHEL, CentOS, Rocky Linux, AlmaLinux"
            echo "  - Arch-based: Arch Linux, Manjaro, EndeavourOS, Garuda Linux, CachyOS"
            exit 1
            ;;
    esac
}

# Main installation function
main() {
    print_status "OxMameUI development setup"
    echo "========================================"
    echo ""
    
    # Check if running as root
    if [[ $EUID -eq 0 ]]; then
        print_error "This script should not be run as root"
        exit 1
    fi
    
    # Check if we're on Linux
    if [[ "$OSTYPE" != "linux-gnu"* ]]; then
        print_error "This script is designed for Linux systems only"
        exit 1
    fi
    
    # Detect distribution
    detect_distribution
    
    # Get the appropriate installation script next to this script
    INSTALL_NAME=$(get_install_script)
    INSTALL_SCRIPT="$SCRIPT_DIR/$INSTALL_NAME"
    
    # Check if the script exists
    if [ ! -f "$INSTALL_SCRIPT" ]; then
        print_error "Installation script not found: $INSTALL_SCRIPT"
        print_status "Please ensure all installation scripts are in the same directory"
        exit 1
    fi
    
    print_status "Running $INSTALL_NAME for $DISTRO..."
    echo ""
    
    # Run the appropriate installation script from its own directory
    (cd -- "$SCRIPT_DIR" && bash "$INSTALL_SCRIPT")
}

# Run the main function
main "$@" 