FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    openssh-server \
    sudo \
    ca-certificates \
    curl \
    nano \
    vim-tiny \
    procps \
    iproute2 \
    && rm -rf /var/lib/apt/lists/*

# Create dev user with password "dev" and passwordless sudo
RUN useradd -m -s /bin/bash dev \
    && echo "dev:dev" | chpasswd \
    && usermod -aG sudo dev \
    && echo "dev ALL=(ALL) NOPASSWD:ALL" > /etc/sudoers.d/dev \
    && chmod 0440 /etc/sudoers.d/dev

# Configure SSH server
RUN mkdir -p /run/sshd \
    && sed -i 's/#PasswordAuthentication yes/PasswordAuthentication yes/' /etc/ssh/sshd_config \
    && sed -i 's/#PubkeyAuthentication yes/PubkeyAuthentication yes/' /etc/ssh/sshd_config \
    && sed -i 's/#PermitRootLogin prohibit-password/PermitRootLogin no/' /etc/ssh/sshd_config \
    && ssh-keygen -A

# Authorize the reproducible dev SSH key for passwordless key login testing
COPY dev_ed25519.pub /home/dev/.ssh/authorized_keys
RUN chmod 700 /home/dev/.ssh \
    && chmod 600 /home/dev/.ssh/authorized_keys \
    && chown -R dev:dev /home/dev/.ssh

EXPOSE 22

CMD ["/usr/sbin/sshd", "-D", "-e"]
